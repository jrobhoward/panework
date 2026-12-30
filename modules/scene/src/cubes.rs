use modshell_sdk::Canvas;
use modshell_sdk::wgpu::{self, util::DeviceExt as _};

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// What is needed to draw the cubes, and is kept between frames.
pub(crate) struct Cubes {
    pipeline: wgpu::RenderPipeline,
    view: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    targets: Option<Targets>,
}

/// Textures of the size of the canvas.
struct Targets {
    size: wgpu::Extent3d,
    /// Has several samples per pixel, for smooth edges.
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

impl Cubes {
    pub(crate) fn new(canvas: &Canvas) -> Self {
        let device = canvas.device();
        let shader = device.create_shader_module(wgpu::include_wgsl!("cubes.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cubes"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..wgpu::MultisampleState::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(canvas.texture().format().into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("view"),
            contents: &[0; 16],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            view,
            bindings,
            targets: None,
        }
    }

    /// Draws the cubes, turned by `angles` around the vertical axis, and up or down.
    pub(crate) fn draw(&mut self, canvas: &Canvas, angles: [f32; 2]) {
        let size = canvas.texture().size();
        if self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.size != size)
        {
            self.targets = Some(Targets::new(canvas));
        }
        let Some(targets) = &self.targets else {
            return;
        };
        #[allow(clippy::cast_precision_loss, reason = "a texture is not that large")]
        let aspect = size.width as f32 / size.height as f32;
        let mut view = Vec::with_capacity(16);
        for value in [angles[0], angles[1], aspect, 0.0] {
            view.extend_from_slice(&value.to_le_bytes());
        }
        canvas.queue().write_buffer(&self.view, 0, &view);

        let target = canvas
            .texture()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = canvas
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cubes"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(&target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.05,
                        g: 0.07,
                        b: 0.12,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..wgpu::RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..36, 0..1000);
        drop(pass);
        canvas.queue().submit([encoder.finish()]);
    }
}

impl Targets {
    fn new(canvas: &Canvas) -> Self {
        let size = canvas.texture().size();
        let texture = |format| {
            let texture = canvas.device().create_texture(&wgpu::TextureDescriptor {
                label: Some("cubes"),
                size,
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            size,
            color: texture(canvas.texture().format()),
            depth: texture(DEPTH),
        }
    }
}
