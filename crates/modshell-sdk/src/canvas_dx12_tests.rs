use std::sync::OnceLock;

use modshell_abi::backend;
use pollster::block_on;
use wgpu::hal::dx12::Api as Dx12;
use windows::core::Interface;

use super::*;
use crate::egui::{Context, RawInput, vec2};

/// Plays the shell, with a device of its own.
struct Shell {
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture: wgpu::Texture,
}

impl Shell {
    fn new() -> Self {
        // Shared, since a second instance would turn on the debug layer while there is a device.
        static ADAPTER: OnceLock<wgpu::Adapter> = OnceLock::new();
        let adapter = ADAPTER.get_or_init(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default());
            block_on(adapter).expect("this test needs Direct3D 12")
        });
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let texture = device.create_texture(&descriptor(&raw_canvas()));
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
        Self {
            device,
            queue,
            texture,
        }
    }

    fn canvas(&self) -> RawCanvas {
        // SAFETY: they are only looked at.
        unsafe {
            RawCanvas {
                backend: backend::DX12,
                device: self.device.as_hal::<Dx12>().unwrap().raw_device().as_raw(),
                queue: self.queue.as_hal::<Dx12>().unwrap().as_raw().as_raw(),
                texture: self
                    .texture
                    .as_hal::<Dx12>()
                    .unwrap()
                    .raw_resource()
                    .as_raw(),
                ..raw_canvas()
            }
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

fn raw_canvas() -> RawCanvas {
    RawCanvas {
        size: RAW_SIZE,
        backend: 0,
        width: 16,
        height: 16,
        device: ptr::null_mut(),
        queue: ptr::null_mut(),
        texture: ptr::null_mut(),
    }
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
fn open____debug_build____does_not_remove_the_shells_device() {
    let shell = Shell::new();

    // SAFETY: the handles are those of the shell above.
    let gpu = unsafe { native::open(&shell.canvas()) };

    assert!(gpu.is_some());
    // SAFETY: the device is only looked at.
    let reason = unsafe {
        let device = shell.device.as_hal::<Dx12>().unwrap();
        device.raw_device().GetDeviceRemovedReason()
    };
    assert!(reason.is_ok(), "{reason:?}");
}

#[test]
fn open____not_usable____is_refused() {
    let shell = Shell::new();
    let good = shell.canvas();
    let bad = [
        RawCanvas {
            backend: backend::VULKAN,
            ..good
        },
        RawCanvas {
            device: ptr::null_mut(),
            ..good
        },
        RawCanvas {
            queue: ptr::null_mut(),
            ..good
        },
    ];

    for raw in bad {
        // SAFETY: the pointers are null, or those of the shell above.
        assert!(unsafe { native::open(&raw) }.is_none());
    }
    // SAFETY: as above.
    let gpu = unsafe { native::open(&good) }.unwrap();
    let no_texture = RawCanvas {
        texture: ptr::null_mut(),
        ..good
    };
    // SAFETY: the texture is null.
    assert!(unsafe { native::texture(&gpu.device, &no_texture) }.is_none());
}
