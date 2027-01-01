//! The module `scene` draws with wgpu 31, and the shell with wgpu 30.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy does not see that the helpers belong to tests"
)]

use egui::{Context, RawInput};
use modshell_host::{Catalogue, Trust};
use modshell_testing::ModulesDir;

#[test]
fn canvas____no_renderer____the_panel_says_so_and_works() {
    let modules = ModulesDir::new().with_module("scene");
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None);
    let mut panel = catalogue.create_panel("scene.main").unwrap();

    for _ in 0..3 {
        let output = ctx.run_ui(RawInput::default(), |ui| panel.show(ui));
        output.drop_without_applying_deltas();
    }

    assert!(panel.error().is_none());
    assert!(panel.frames() > 0);
}

/// Needs a GPU, or on Linux at least Mesa's llvmpipe.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod with_gpu {
    #[cfg(all(windows, debug_assertions))]
    use std::ffi::CStr;
    use std::sync::mpsc;

    use egui::epaint::ClippedPrimitive;
    use egui::{Event, Pos2, Rect, pos2, vec2};
    use egui_wgpu::{RenderState, ScreenDescriptor, wgpu};
    use modshell_host::Panel;
    use modshell_testing::{click, gpu};
    #[cfg(all(windows, debug_assertions))]
    use wgpu::hal::dx12::Api as Dx12;
    #[cfg(all(windows, debug_assertions))]
    use windows::{
        Win32::Graphics::Direct3D12::{
            D3D12_MESSAGE, D3D12_MESSAGE_ID,
            D3D12_MESSAGE_ID_CLEARDEPTHSTENCILVIEW_MISMATCHINGCLEARVALUE,
            D3D12_MESSAGE_ID_CLEARRENDERTARGETVIEW_MISMATCHINGCLEARVALUE,
            D3D12_MESSAGE_ID_CREATE_SAMPLER_COMPARISON_FUNC_IGNORED,
            D3D12_MESSAGE_SEVERITY_WARNING, ID3D12InfoQueue,
        },
        core::Interface as _,
    };

    use super::*;

    const SCALE: f32 = 2.0;
    /// The checkbox "Turn".
    const TURN: Pos2 = pos2(16.0, 17.0);
    const BACKGROUND: [u8; 4] = [13, 18, 31, 255];

    /// A window without a screen. Its picture can be read.
    struct Window {
        ctx: Context,
        gpu: RenderState,
        catalogue: Catalogue,
        panel: Panel,
        size: [u16; 2],
        time: f64,
        _modules: ModulesDir,
    }

    struct Picture {
        width: usize,
        /// Red, green, blue and alpha.
        pixels: Vec<[u8; 4]>,
    }

    impl Picture {
        /// The pixels of this rectangle, which is in points.
        fn part(&self, rect: Rect) -> Vec<[u8; 4]> {
            let rows = self.pixels.chunks(self.width).enumerate();
            let inside =
                |x: usize, y: usize| rect.contains(pos2(x as f32 / SCALE, y as f32 / SCALE));
            rows.flat_map(|(y, row)| {
                let row = row.iter().enumerate();
                row.filter(move |(x, _)| inside(*x, y))
                    .map(|(_, pixel)| *pixel)
            })
            .collect()
        }

        /// How many pixels of the cubes are in the canvas.
        fn cubes(&self) -> usize {
            let height = (self.pixels.len() / self.width) as f32 / SCALE;
            // Below egui's text.
            let canvas = Rect::from_min_max(
                pos2(12.0, 60.0),
                pos2(self.width as f32 / SCALE - 12.0, height - 12.0),
            );
            let part = self.part(canvas);
            assert!(part.contains(&BACKGROUND));
            part.iter().filter(|pixel| **pixel != BACKGROUND).count()
        }
    }

    impl Window {
        fn new() -> Self {
            let modules = ModulesDir::new().with_module("scene");
            let ctx = Context::default();
            let gpu = gpu();
            let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None);
            catalogue.set_renderer(&gpu);
            let panel = catalogue.create_panel("scene.main").unwrap();
            let mut window = Self {
                ctx,
                gpu,
                catalogue,
                panel,
                size: [400, 300],
                time: 0.0,
                _modules: modules,
            };
            for _ in 0..5 {
                window.frame(vec![]);
            }
            window
        }

        fn frame(&mut self, events: Vec<Event>) -> Picture {
            self.time += 1.0 / 60.0;
            let [width, height] = self.size.map(f32::from);
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                time: Some(self.time),
                focused: true,
                events,
                max_texture_side: Some(8192),
                ..RawInput::default()
            };
            let viewport = input.viewports.entry(input.viewport_id).or_default();
            viewport.native_pixels_per_point = Some(SCALE);
            let mut output = self.ctx.run_ui(input, |ui| self.panel.show(ui));
            self.catalogue.deliver_changes();
            let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
            let mut renderer = self.gpu.renderer.write();
            for (id, deltas) in output.textures_delta.set.drain() {
                for delta in deltas {
                    renderer.update_texture(&self.gpu.device, &self.gpu.queue, id, &delta);
                }
            }
            let free: Vec<_> = output.textures_delta.free.drain().collect();
            drop(renderer);
            let picture = self.paint(&jobs);
            for id in free {
                self.gpu.renderer.write().free_texture(&id);
            }
            picture
        }

        fn click(&mut self, pos: Pos2) {
            for event in click(pos) {
                self.frame(vec![event]);
            }
        }

        fn paint(&self, jobs: &[ClippedPrimitive]) -> Picture {
            let [width, height] = self.size.map(|side| u32::from(side) * 2);
            let (device, queue) = (&self.gpu.device, &self.gpu.queue);
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let target = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.gpu.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let screen = ScreenDescriptor {
                size_in_pixels: [width, height],
                pixels_per_point: SCALE,
            };
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let mut renderer = self.gpu.renderer.write();
            renderer.update_buffers(device, queue, &mut encoder, jobs, &screen);
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..wgpu::RenderPassDescriptor::default()
            });
            renderer.render(&mut pass.forget_lifetime(), jobs, &screen);
            drop(renderer);
            let bytes_per_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(bytes_per_row) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: None,
                    },
                },
                size,
            );
            queue.submit([encoder.finish()]);
            let (sender, receiver) = mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                sender.send(result).unwrap();
            });
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            receiver.recv().unwrap().unwrap();
            let data = buffer.get_mapped_range(..).unwrap();
            let rows = data.chunks(bytes_per_row as usize);
            let pixels = rows.flat_map(|row| row[..width as usize * 4].as_chunks::<4>().0);
            Picture {
                width: width as usize,
                pixels: pixels.copied().collect(),
            }
        }
    }

    #[test]
    fn canvas____drawn_with_another_wgpu____is_shown_with_text_on_top() {
        let mut window = Window::new();

        let picture = window.frame(vec![]);

        assert!(window.panel.error().is_none());
        assert!(picture.cubes() > 20_000);
        let label = picture.part(Rect::from_min_size(pos2(16.0, 40.0), vec2(200.0, 20.0)));
        assert!(label.contains(&[255; 4]));
    }

    #[test]
    fn canvas____nothing_happens____keeps_its_picture_without_drawing() {
        let mut window = Window::new();
        let before = window.frame(vec![]);
        let frames = window.panel.frames();

        let after = window.frame(vec![]);

        assert_eq!(window.panel.frames(), frames);
        assert!(before.pixels == after.pixels);
    }

    #[test]
    fn canvas____turning____changes_in_every_frame() {
        let mut window = Window::new();
        window.click(TURN);
        let mut last = window.frame(vec![]);

        for _ in 0..10 {
            let next = window.frame(vec![]);

            assert!(next.pixels != last.pixels);
            assert!(next.cubes() > 20_000);
            last = next;
        }
    }

    #[test]
    fn canvas____resized_in_every_frame____fits_and_is_never_empty() {
        let mut window = Window::new();
        window.click(TURN);

        for step in 0..60 {
            window.size = [400 - step * 3, 300 - step * 2];
            // The picture belongs to the size of the same frame.
            assert!(window.frame(vec![]).cubes() > 3_000);
        }

        assert!(window.panel.error().is_none());
    }

    /// Pixels can look right even if a texture is in the wrong state. Needs "Graphics Tools", an optional feature of
    /// Windows. wgpu turns the debug layer on in debug builds.
    #[cfg(all(windows, debug_assertions))]
    #[test]
    fn canvas____turning_and_resized____debug_layer_reports_nothing() {
        let mut window = Window::new();
        // Otherwise it drops messages once there are 1024.
        // SAFETY: the queue is valid.
        unsafe { debug_queue(&window.gpu.device).SetMessageCountLimit(u64::MAX) }.unwrap();
        window.click(TURN);

        for step in 0..20 {
            window.size = [400 - step * 3, 300 - step * 2];
            window.frame(vec![]);
            window.frame(vec![]);
        }

        let messages = debug_messages(&window.gpu.device);
        assert!(messages.is_empty(), "{messages:#?}");
    }

    #[cfg(all(windows, debug_assertions))]
    fn debug_queue(device: &wgpu::Device) -> ID3D12InfoQueue {
        // SAFETY: the device is only looked at.
        let device = unsafe { device.as_hal::<Dx12>() }.unwrap();
        let Ok(queue) = device.raw_device().cast() else {
            panic!("this test needs the optional feature \"Graphics Tools\" of Windows");
        };
        queue
    }

    /// The warnings and errors of Direct3D's debug layer. Tests that run at the same time share the device of the
    /// system, and so the messages.
    #[cfg(all(windows, debug_assertions))]
    fn debug_messages(device: &wgpu::Device) -> Vec<String> {
        // wgpu does not say with which color a texture will be cleared, which is only slower. It also sets a
        // function in samplers that do not use one.
        const HARMLESS: [D3D12_MESSAGE_ID; 3] = [
            D3D12_MESSAGE_ID_CLEARRENDERTARGETVIEW_MISMATCHINGCLEARVALUE,
            D3D12_MESSAGE_ID_CLEARDEPTHSTENCILVIEW_MISMATCHINGCLEARVALUE,
            D3D12_MESSAGE_ID_CREATE_SAMPLER_COMPARISON_FUNC_IGNORED,
        ];

        let queue = debug_queue(device);
        // SAFETY: the queue is valid.
        let count = unsafe { queue.GetNumStoredMessages() };
        let messages = (0..count).filter_map(|index| {
            let mut size = 0;
            // SAFETY: without a message, this only returns its size.
            unsafe { queue.GetMessage(index, None, &raw mut size) }.unwrap();
            // `u64` for the alignment.
            let mut buffer = vec![0_u64; size.div_ceil(size_of::<u64>())];
            let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
            // SAFETY: the buffer is large enough and aligned. The text is in it, and ends with a zero byte.
            unsafe {
                queue
                    .GetMessage(index, Some(message), &raw mut size)
                    .unwrap();
                let message = &*message;
                let text = CStr::from_ptr(message.pDescription.cast()).to_string_lossy();
                // Lower is worse.
                let matters = message.Severity.0 <= D3D12_MESSAGE_SEVERITY_WARNING.0
                    && !HARMLESS.contains(&message.ID);
                matters.then(|| text.into_owned())
            }
        });
        messages.collect()
    }

    #[test]
    fn canvas____hidden_panel_shown_again____is_still_there() {
        let mut window = Window::new();
        for _ in 0..3 {
            let output = window.ctx.run_ui(RawInput::default(), |_| {});
            output.drop_without_applying_deltas();
        }

        assert!(window.frame(vec![]).cubes() > 20_000);
    }
}
