use std::cell::RefCell;
use std::ffi::c_void;
use std::hash::{DefaultHasher, Hash, Hasher as _};
use std::mem::ManuallyDrop;
use std::ptr;

use modshell_abi::{CANVAS_BIT, Canvas as RawCanvas};

use crate::CallError;
use crate::egui::{TextureId, Ui, Vec2};
use crate::wgpu;

/// A part of a panel that a module draws into with the GPU. See [`Host::canvas`](crate::Host::canvas).
#[derive(Debug)]
pub struct Canvas {
    id: TextureId,
    gpu: Gpu,
    texture: wgpu::Texture,
}

impl Canvas {
    /// The shell's texture, as egui knows it in this panel.
    #[must_use]
    pub fn texture_id(&self) -> TextureId {
        self.id
    }

    /// The device. It is the same one every time, so pipelines and buffers made with it can be kept.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    /// The queue to submit to. Use it only in [`UiModule::ui`](crate::UiModule::ui), and never on another
    /// thread: it is also the shell's, and on some systems two threads must not use it at once.
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.gpu.queue
    }

    /// The texture to draw into. Its format is [`Rgba8Unorm`](wgpu::TextureFormat::Rgba8Unorm) and its alpha is
    /// premultiplied, so parts that are not opaque show the panel behind.
    ///
    /// It is for this frame only, so don't keep it. Work that uses it has to be submitted before
    /// [`UiModule::ui`](crate::UiModule::ui) returns.
    #[must_use]
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

/// Clones refer to the same things.
#[derive(Debug, Clone)]
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

thread_local! {
    /// The shell's device and queue, wrapped in this module's wgpu. The shell has only one of each. They are
    /// never dropped, for the same reason as the module.
    static GPU: RefCell<Option<ManuallyDrop<Gpu>>> = const { RefCell::new(None) };
    /// The textures of the frame that is being drawn, with the shell's handles. Never dropped either.
    static LENT: RefCell<ManuallyDrop<Vec<(*mut c_void, wgpu::Texture)>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

/// Gets a canvas through `request`, which fills in the struct.
pub(crate) fn get(
    ui: &Ui,
    name: impl Hash,
    size: Vec2,
    request: impl FnOnce(u64, [u32; 2], &mut RawCanvas) -> Result<(), CallError>,
) -> Result<Canvas, CallError> {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    let id = hasher.finish() & !CANVAS_BIT;
    let limit = ui.input(|input| input.max_texture_side);
    let size = [size.x, size.y].map(|side| pixels(side * ui.pixels_per_point(), limit));
    let mut raw = RawCanvas {
        size: RAW_SIZE,
        backend: 0,
        width: 0,
        height: 0,
        device: ptr::null_mut(),
        queue: ptr::null_mut(),
        texture: ptr::null_mut(),
    };
    request(id, size, &mut raw)?;
    let known = GPU.with(|gpu| gpu.borrow().as_deref().cloned());
    let gpu = match known {
        Some(gpu) => gpu,
        None => {
            // SAFETY: the host has just filled in the struct.
            let gpu = unsafe { native::open(&raw) }.ok_or(CallError::Unavailable)?;
            GPU.with(|slot| slot.replace(Some(ManuallyDrop::new(gpu.clone()))));
            gpu
        }
    };
    // A module can ask for the same canvas twice in one frame.
    let lent = LENT.with(|lent| {
        let lent = lent.borrow();
        let mut lent = lent.iter();
        lent.find_map(|(handle, texture)| (*handle == raw.texture).then(|| texture.clone()))
    });
    let texture = match lent {
        Some(texture) => texture,
        None => {
            // SAFETY: as above, and the texture belongs to the host's only device. It is not wrapped yet.
            let texture =
                unsafe { native::texture(&gpu.device, &raw) }.ok_or(CallError::Unavailable)?;
            LENT.with(|lent| lent.borrow_mut().push((raw.texture, texture.clone())));
            texture
        }
    };
    Ok(Canvas {
        id: TextureId::User(id),
        gpu,
        texture,
    })
}

/// Gives the canvases of a frame back to the shell. Called when the panel is drawn, and before that is returned.
pub(crate) fn finish() {
    let lent = LENT.with(|lent| std::mem::take(&mut **lent.borrow_mut()));
    let gpu = GPU.with(|gpu| gpu.borrow().as_deref().cloned());
    if let Some(gpu) = gpu
        && !lent.is_empty()
    {
        let textures: Vec<_> = lent.into_iter().map(|(_, texture)| texture).collect();
        native::give_back(&gpu, &textures);
    }
}

/// What the contract says about the texture.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn descriptor(raw: &RawCanvas) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("the shell's canvas"),
        size: wgpu::Extent3d {
            width: raw.width,
            height: raw.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "it is a small struct with a fixed layout"
)]
const RAW_SIZE: u32 = size_of::<RawCanvas>() as u32;

/// At least one, so that an empty space is not an error.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast from `f32` stops at the limits of the type, and makes NaN zero"
)]
fn pixels(side: f32, limit: usize) -> u32 {
    let limit = u32::try_from(limit).unwrap_or(u32::MAX).max(1);
    (side.round() as u32).clamp(1, limit)
}

#[cfg(target_os = "macos")]
mod native {
    use modshell_abi::{Canvas as RawCanvas, backend};
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_metal::{MTLCommandQueue, MTLDevice, MTLTexture, MTLTextureType};
    use wgpu::hal::metal::{self, Api as Metal};
    use wgpu::hal::{CopyExtent, OpenDevice};

    use super::Gpu;
    use crate::wgpu;

    /// Wraps the shell's device and queue.
    ///
    /// # Safety
    ///
    /// `raw` was filled in by the host during the running call.
    pub(super) unsafe fn open(raw: &RawCanvas) -> Option<Gpu> {
        if raw.backend != backend::METAL {
            return None;
        }
        // SAFETY: for this backend, they are a device and a queue, or null. The host keeps them for the
        // whole call, and they are retained here.
        let (device, queue) = unsafe {
            (
                Retained::retain(raw.device.cast::<ProtocolObject<dyn MTLDevice>>())?,
                Retained::retain(raw.queue.cast::<ProtocolObject<dyn MTLCommandQueue>>())?,
            )
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // A Mac can have several GPUs.
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::METAL));
        let adapter = adapters.into_iter().find(|adapter| {
            // SAFETY: the adapter is only looked at.
            let adapter = unsafe { adapter.as_hal::<Metal>() };
            adapter.is_some_and(|adapter| adapter.raw_device().registryID() == device.registryID())
        })?;
        let limits = adapter.limits();
        // SAFETY: the device is one that this adapter could have opened, and the queue belongs to it. No
        // features are asked for, and the limits are those of the adapter.
        let open = unsafe {
            OpenDevice::<Metal> {
                device: metal::Device::device_from_raw(device, wgpu::Features::empty(), &limits),
                queue: metal::Queue::queue_from_raw(queue, 1.0),
            }
        };
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("the shell's device"),
            required_limits: limits,
            ..wgpu::DeviceDescriptor::default()
        };
        // SAFETY: `open` was made for this adapter, with the features and limits of the descriptor.
        let opened = unsafe { adapter.create_device_from_hal(open, &descriptor) };
        let (device, queue) = opened.ok()?;
        Some(Gpu { device, queue })
    }

    /// Wraps the shell's texture. This is cheap enough to do in every frame.
    ///
    /// # Safety
    ///
    /// `raw` was filled in by the host during the running call, and `device` wraps the device in it.
    pub(super) unsafe fn texture(device: &wgpu::Device, raw: &RawCanvas) -> Option<wgpu::Texture> {
        if raw.backend != backend::METAL {
            return None;
        }
        // SAFETY: for this backend, it is a texture or null. It is retained here.
        let texture =
            unsafe { Retained::retain(raw.texture.cast::<ProtocolObject<dyn MTLTexture>>()) }?;
        let descriptor = super::descriptor(raw);
        let extent = CopyExtent {
            width: raw.width,
            height: raw.height,
            depth: 1,
        };
        // SAFETY: the contract says that the texture is like this.
        let texture = unsafe {
            metal::Device::texture_from_raw(
                texture,
                descriptor.format,
                MTLTextureType::Type2D,
                1,
                1,
                extent,
                None,
            )
        };
        // SAFETY: the texture belongs to this device and is as described. The host gave it defined contents.
        Some(unsafe {
            device.create_texture_from_hal::<Metal>(
                texture,
                &descriptor,
                wgpu::TextureUses::UNINITIALIZED,
                true,
            )
        })
    }

    /// Nothing to do: Metal has no layouts, and the module's wgpu retains the textures.
    pub(super) fn give_back(_gpu: &Gpu, _textures: &[wgpu::Texture]) {}
}

#[cfg(target_os = "linux")]
#[path = "canvas_vulkan.rs"]
mod native;

#[cfg(windows)]
#[path = "canvas_dx12.rs"]
mod native;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod native {
    use modshell_abi::Canvas as RawCanvas;

    use super::Gpu;
    use crate::wgpu;

    /// # Safety
    ///
    /// Nothing is needed. It is unsafe on other systems.
    pub(super) unsafe fn open(_raw: &RawCanvas) -> Option<Gpu> {
        None
    }

    /// # Safety
    ///
    /// Nothing is needed. It is unsafe on other systems.
    pub(super) unsafe fn texture(
        _device: &wgpu::Device,
        _raw: &RawCanvas,
    ) -> Option<wgpu::Texture> {
        None
    }

    pub(super) fn give_back(_gpu: &Gpu, _textures: &[wgpu::Texture]) {}
}

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod canvas_tests;
