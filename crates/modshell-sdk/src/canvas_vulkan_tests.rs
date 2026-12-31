use std::ffi::{CStr, c_char};
use std::mem;
use std::sync::OnceLock;

use ash::vk::{self, Handle};
use modshell_abi::{GetInstanceProcAddr, VulkanDevice, backend};
use pollster::block_on;
use wgpu::hal::vulkan::Api as Vulkan;

use super::*;
use crate::egui::{Context, RawInput, vec2};

/// Plays the shell, with a device of its own. Needs a Vulkan driver, such as Mesa's llvmpipe.
struct Shell {
    queue: wgpu::Queue,
    description: VulkanDevice,
    texture: wgpu::Texture,
}

impl Shell {
    fn new() -> Self {
        // Shared, since Vulkan's loader does not always survive several instances on several threads.
        static ADAPTER: OnceLock<wgpu::Adapter> = OnceLock::new();
        let adapter = ADAPTER.get_or_init(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::VULKAN,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default());
            block_on(adapter).expect("this test needs a Vulkan driver")
        });
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let texture = device.create_texture(&descriptor(&raw_canvas(16, 16)));
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        clear(&mut encoder, &view);
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: &texture,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );
        queue.submit([encoder.finish()]);
        // The shell never destroys its device either.
        mem::forget(device.clone());
        Self {
            description: describe(&device),
            queue,
            texture,
        }
    }

    fn canvas(&self) -> RawCanvas {
        // SAFETY: they are only looked at.
        let (queue, image) = unsafe {
            (
                self.queue.as_hal::<Vulkan>().unwrap().as_raw(),
                self.texture.as_hal::<Vulkan>().unwrap().raw_handle(),
            )
        };
        RawCanvas {
            backend: backend::VULKAN,
            device: ptr::from_ref(&self.description).cast_mut().cast(),
            queue: pointer(queue),
            texture: pointer(image),
            ..raw_canvas(16, 16)
        }
    }

    /// Draws a frame of a panel that asks for this canvas.
    fn frame(&self, mut ui: impl FnMut(&dyn Fn() -> Canvas)) {
        let output = Context::default().run_ui(RawInput::default(), |inner| {
            ui(&|| {
                let request = |_, _, raw: &mut RawCanvas| {
                    *raw = self.canvas();
                    Ok(())
                };
                get(inner, "canvas", vec2(16.0, 16.0), request).unwrap()
            });
        });
        output.drop_without_applying_deltas();
        finish();
    }
}

fn raw_canvas(width: u32, height: u32) -> RawCanvas {
    RawCanvas {
        size: RAW_SIZE,
        backend: 0,
        width,
        height,
        device: ptr::null_mut(),
        queue: ptr::null_mut(),
        texture: ptr::null_mut(),
    }
}

/// The same as in the shell, for this version of wgpu.
fn describe(device: &wgpu::Device) -> VulkanDevice {
    // SAFETY: the device is only looked at.
    let shared = unsafe { device.as_hal::<Vulkan>() }.unwrap();
    let instance = shared.shared_instance();
    let names = |names: &[&'static CStr]| -> &'static [*const c_char] {
        Vec::leak(names.iter().map(|name| name.as_ptr()).collect())
    };
    let instance_extensions = names(instance.extensions());
    let device_extensions = names(shared.enabled_device_extensions());
    VulkanDevice {
        size: size_of::<VulkanDevice>().try_into().unwrap(),
        instance_version: instance.instance_api_version(),
        queue_family: shared.queue_family_index(),
        queue_index: shared.queue_index(),
        // SAFETY: both are the type of `vkGetInstanceProcAddr`.
        get_instance_proc_addr: unsafe {
            mem::transmute::<vk::PFN_vkGetInstanceProcAddr, GetInstanceProcAddr>(
                instance.entry().static_fn().get_instance_proc_addr,
            )
        },
        instance: pointer(instance.raw_instance().handle()),
        physical_device: pointer(shared.raw_physical_device()),
        device: pointer(shared.raw_device().handle()),
        instance_extensions: instance_extensions.as_ptr(),
        instance_extension_count: instance_extensions.len(),
        device_extensions: device_extensions.as_ptr(),
        device_extension_count: device_extensions.len(),
    }
}

fn pointer(handle: impl Handle) -> *mut c_void {
    ptr::with_exposed_provenance_mut(handle.as_raw().try_into().unwrap())
}

fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations::default(),
        })],
        ..wgpu::RenderPassDescriptor::default()
    });
}

/// Draws into the canvas. Returns the error of wgpu, if any.
fn draw(canvas: &Canvas) -> Option<wgpu::Error> {
    let errors = canvas
        .device()
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let view = canvas
        .texture()
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = canvas
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    clear(&mut encoder, &view);
    canvas.queue().submit([encoder.finish()]);
    block_on(errors.pop())
}

#[test]
fn get____twice_in_one_frame____is_one_texture() {
    let shell = Shell::new();

    shell.frame(|canvas| {
        let (first, second) = (canvas(), canvas());

        assert_eq!(first.texture(), second.texture());
        assert!(draw(&first).is_none());
        assert!(draw(&second).is_none());
    });

    // The next frame has a new one, on the same device.
    shell.frame(|canvas| assert!(draw(&canvas()).is_none()));
}

#[test]
fn finish____canvas_was_kept____can_not_be_drawn_into() {
    let shell = Shell::new();
    let mut kept = None;

    shell.frame(|canvas| kept = Some(canvas()));

    let kept = kept.unwrap();
    assert!(draw(&kept).is_some());
    // The device and other textures still work.
    shell.frame(|canvas| assert!(draw(&canvas()).is_none()));
}

#[test]
fn open____not_a_usable_description____is_refused() {
    let shell = Shell::new();
    let good = shell.canvas();
    let mut older = shell.description;
    older.size -= 1;
    let mut incomplete = shell.description;
    incomplete.device_extensions = ptr::null();
    let with_device = |device: *const VulkanDevice| RawCanvas {
        device: device.cast_mut().cast(),
        ..good
    };
    let bad = [
        RawCanvas {
            backend: backend::METAL,
            ..good
        },
        with_device(ptr::null()),
        with_device(&older),
        with_device(&incomplete),
    ];

    for raw in bad {
        // SAFETY: the pointers are null, or point to descriptions that live until after the call.
        assert!(unsafe { native::open(&raw) }.is_none());
    }
    // SAFETY: as above.
    let gpu = unsafe { native::open(&good) }.unwrap();
    let no_image = RawCanvas {
        texture: ptr::null_mut(),
        ..good
    };
    // SAFETY: the image is null.
    assert!(unsafe { native::texture(&gpu.device, &no_image) }.is_none());
}
