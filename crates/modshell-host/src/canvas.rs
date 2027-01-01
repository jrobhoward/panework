use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::{iter, mem};

use egui::TextureId;
use egui::mutex::RwLock;
use egui_wgpu::{RenderState, Renderer, wgpu};
#[cfg(target_os = "linux")]
use modshell_abi::VulkanDevice;
use modshell_abi::{CANVAS_BIT, Canvas, status};

#[cfg(windows)]
use crate::dx12;
#[cfg(target_os = "linux")]
use crate::vulkan;

/// More canvases than this in one panel are a mistake, such as an ID that changes in every frame.
const MAX_CANVASES: usize = 16;

/// The textures that modules draw into, by module and panel.
#[derive(Default)]
pub(crate) struct Canvases {
    gpu: RefCell<Option<Gpu>>,
    panels: RefCell<HashMap<(usize, String), Vec<Entry>>>,
    /// Textures that were replaced while a module draws. It may still use them until it returns.
    replaced: RefCell<Vec<wgpu::Texture>>,
}

/// What the shell draws with. Clones refer to the same things.
#[derive(Clone)]
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Arc<RwLock<Renderer>>,
    /// `None` if the renderer does not use Vulkan.
    #[cfg(target_os = "linux")]
    vulkan: Option<&'static VulkanDevice>,
}

struct Entry {
    id: u64,
    texture: wgpu::Texture,
    /// What the shell's egui calls it.
    shown_as: TextureId,
    /// Whether the module asked for it since the panel was drawn last.
    used: bool,
}

impl Canvases {
    pub(crate) fn set_renderer(&self, state: &RenderState) {
        self.gpu.replace(Some(Gpu {
            device: state.device.clone(),
            queue: state.queue.clone(),
            renderer: Arc::clone(&state.renderer),
            #[cfg(target_os = "linux")]
            vulkan: vulkan::share(&state.device, &state.queue),
        }));
    }

    /// Finds or makes a canvas. The error is a code from [`status`].
    pub(crate) fn get(
        &self,
        module: usize,
        panel_id: &str,
        id: u64,
        size: [u32; 2],
    ) -> Result<Canvas, i32> {
        let gpu = self.gpu.borrow().clone().ok_or(status::UNAVAILABLE)?;
        let limit = gpu.device.limits().max_texture_dimension_2d;
        if id & CANVAS_BIT != 0 || size.iter().any(|side| *side == 0 || *side > limit) {
            return Err(status::INTERNAL);
        }
        let mut panels = self.panels.borrow_mut();
        let entries = panels.entry((module, panel_id.to_owned())).or_default();
        let index = entries.iter().position(|entry| entry.id == id);
        if let Some(entry) = index.map(|index| &mut entries[index]) {
            if [entry.texture.width(), entry.texture.height()] != size {
                let texture = gpu.texture(size);
                gpu.renderer.write().update_egui_texture_from_wgpu_texture(
                    &gpu.device,
                    &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                    wgpu::FilterMode::Linear,
                    entry.shown_as,
                );
                let old = mem::replace(&mut entry.texture, texture);
                self.replaced.borrow_mut().push(old);
            }
            entry.used = true;
            return gpu.handles(&entry.texture).ok_or(status::UNAVAILABLE);
        }
        if entries.len() == MAX_CANVASES {
            return Err(status::INTERNAL);
        }
        let texture = gpu.texture(size);
        // Before it is kept, since this also finds out whether canvases work here at all.
        let canvas = gpu.handles(&texture).ok_or(status::UNAVAILABLE)?;
        let shown_as = gpu.renderer.write().register_native_texture(
            &gpu.device,
            &texture.create_view(&wgpu::TextureViewDescriptor::default()),
            wgpu::FilterMode::Linear,
        );
        entries.push(Entry {
            id,
            texture,
            shown_as,
            used: true,
        });
        Ok(canvas)
    }

    /// Drops the canvases that the module did not ask for while it drew the panel, and returns the others.
    /// All are dropped if it `failed`. Call it after the module has returned.
    pub(crate) fn finish(
        &self,
        module: usize,
        panel_id: &str,
        failed: bool,
    ) -> HashMap<u64, TextureId> {
        let mut shown = HashMap::new();
        let mut unused = Vec::new();
        let mut textures = self.replaced.take();
        if let Some(entries) = self
            .panels
            .borrow_mut()
            .get_mut(&(module, panel_id.to_owned()))
        {
            entries.retain_mut(|entry| {
                let keep = mem::take(&mut entry.used) && !failed;
                if keep {
                    shown.insert(entry.id, entry.shown_as);
                } else {
                    unused.push(entry.shown_as);
                    textures.push(entry.texture.clone());
                }
                keep
            });
        }
        if let Some(gpu) = self.gpu.borrow().clone() {
            let mut renderer = gpu.renderer.write();
            for id in unused {
                renderer.free_texture(&id);
            }
            drop(renderer);
            gpu.release(textures);
        }
        shown
    }

    /// Drops all canvases of a panel that was closed for good.
    pub(crate) fn close(&self, module: usize, panel_id: &str) {
        self.finish(module, panel_id, true);
        let mut panels = self.panels.borrow_mut();
        panels.remove(&(module, panel_id.to_owned()));
    }
}

impl Gpu {
    fn texture(&self, [width, height]: [u32; 2]) -> wgpu::Texture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("modshell canvas"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // The one that egui's renderer asks for.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        // wgpu does not see what the module draws. Without this, it would clear the texture before it is
        // shown first, and so erase that. It would also expect the image in another layout than the module
        // leaves it in.
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        encoder.transition_resources(
            iter::empty(),
            iter::once(wgpu::TextureTransition {
                texture: &texture,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );
        self.queue.submit([encoder.finish()]);
        texture
    }

    /// Drops textures when the GPU is done with them. wgpu waits only for what the shell does with a texture.
    /// This also waits for what modules have submitted.
    fn release(&self, textures: Vec<wgpu::Texture>) {
        if textures.is_empty() {
            return;
        }
        // The end of this submission comes after all work that is in the queue already.
        self.queue.submit([]);
        self.queue.on_submitted_work_done(move || drop(textures));
    }

    /// `None` if the renderer does not use Vulkan.
    #[cfg(target_os = "linux")]
    fn handles(&self, texture: &wgpu::Texture) -> Option<Canvas> {
        let (queue, image) = vulkan::handles(&self.queue, texture)?;
        Some(Canvas {
            size: SIZE,
            backend: modshell_abi::backend::VULKAN,
            width: texture.width(),
            height: texture.height(),
            device: std::ptr::from_ref(self.vulkan?).cast_mut().cast(),
            queue,
            texture: image,
        })
    }

    /// `None` if the renderer does not use Metal.
    #[cfg(target_os = "macos")]
    fn handles(&self, texture: &wgpu::Texture) -> Option<Canvas> {
        use modshell_abi::backend;
        use wgpu::hal::metal::Api as Metal;

        // SAFETY: the three objects are only looked at here, and not destroyed. A module may use them while
        // it runs, and the shell keeps them for longer than that.
        let (device, queue, metal_texture) = unsafe {
            (
                self.device.as_hal::<Metal>()?,
                self.queue.as_hal::<Metal>()?,
                texture.as_hal::<Metal>()?,
            )
        };
        Some(Canvas {
            size: SIZE,
            backend: backend::METAL,
            width: texture.width(),
            height: texture.height(),
            device: pointer(&**device.raw_device()),
            queue: pointer(queue.as_raw()),
            texture: pointer(metal_texture.raw_handle()),
        })
    }

    /// `None` if the renderer does not use Direct3D 12.
    #[cfg(windows)]
    fn handles(&self, texture: &wgpu::Texture) -> Option<Canvas> {
        dx12::canvas(&self.device, &self.queue, texture)
    }

    /// Not built for this system.
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    #[allow(clippy::unused_self, reason = "needed on other systems")]
    fn handles(&self, _texture: &wgpu::Texture) -> Option<Canvas> {
        None
    }
}

#[cfg(target_os = "macos")]
fn pointer<T>(object: &T) -> *mut std::ffi::c_void {
    std::ptr::from_ref(object).cast_mut().cast()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "it is a small struct with a fixed layout"
)]
pub(crate) const SIZE: u32 = size_of::<Canvas>() as u32;

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod canvas_tests;
