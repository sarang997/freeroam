//! What happens to light on its way to the screen: bloom, the film curve and grading.
use super::{Gpu, HDR};
use wgpu as w;

/// Steps down, each half the size of the one before.
const STEPS: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub bloom: f32,
    pub sharpen: f32,
    pub vignette: f32,
    /// Around a middle grey. 1 is how the film is meant to look.
    pub contrast: f32,
    pub saturation: f32,
    /// From -1, cold, to 1, warm.
    pub warmth: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            bloom: 0.045,
            sharpen: 0.22,
            vignette: 0.2,
            contrast: 1.,
            saturation: 1.,
            warmth: 0.,
        }
    }
}

pub struct Post {
    layout: w::BindGroupLayout,
    sampler: w::Sampler,
    setup: w::Buffer,
    first: w::RenderPipeline,
    down: w::RenderPipeline,
    up: w::RenderPipeline,
    develop: w::RenderPipeline,
    encode: bool,
    chain: Vec<w::TextureView>,
    smallest: Option<w::Texture>,
    groups: Vec<w::BindGroup>,
    last: Option<w::BindGroup>,
}

impl Post {
    pub fn new(g: &Gpu, target: w::TextureFormat) -> Self {
        let d = &g.device;
        let texture = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture {
                sample_type: w::TextureSampleType::Float { filterable: true },
                view_dimension: w::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                texture(0),
                w::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Sampler(w::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(2),
                w::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Buffer {
                        ty: w::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let module = d.create_shader_module(w::include_wgsl!("post.wgsl"));
        let pipes = d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry, format, blend| {
            d.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipes),
                vertex: w::VertexState {
                    module: &module,
                    entry_point: Some("corner"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(w::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(w::ColorTargetState {
                        format,
                        blend,
                        write_mask: w::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let mix = w::BlendComponent {
            src_factor: w::BlendFactor::Constant,
            dst_factor: w::BlendFactor::OneMinusConstant,
            operation: w::BlendOperation::Add,
        };
        Self {
            first: pipeline("first", HDR, None),
            down: pipeline("down", HDR, None),
            up: pipeline(
                "up",
                HDR,
                Some(w::BlendState {
                    color: mix,
                    alpha: mix,
                }),
            ),
            develop: pipeline("develop", target, None),
            encode: !target.is_srgb(),
            layout,
            sampler: d.create_sampler(&w::SamplerDescriptor {
                label: Some("post"),
                mag_filter: w::FilterMode::Linear,
                min_filter: w::FilterMode::Linear,
                ..Default::default()
            }),
            setup: d.create_buffer(&w::BufferDescriptor {
                label: Some("post"),
                size: 64,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            chain: vec![],
            smallest: None,
            groups: vec![],
            last: None,
        }
    }

    /// The last picture on the way down, which nothing is drawn over.
    pub fn smallest(&self) -> Option<&w::Texture> {
        self.smallest.as_ref()
    }

    /// Makes room for a picture of another size.
    pub fn resize(&mut self, d: &w::Device, scene: &w::TextureView, size: [u32; 2]) {
        let pictures: Vec<w::Texture> = (1..=STEPS)
            .map(|i| {
                d.create_texture(&w::TextureDescriptor {
                    label: Some("bloom"),
                    size: w::Extent3d {
                        width: (size[0] >> i).max(1),
                        height: (size[1] >> i).max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: w::TextureDimension::D2,
                    format: HDR,
                    usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
            })
            .collect();
        self.chain = pictures.iter().map(|t| t.create_view(&Default::default())).collect();
        self.smallest = pictures.into_iter().next_back();
        let group = |source: &w::TextureView, bloom: &w::TextureView| {
            d.create_bind_group(&w::BindGroupDescriptor {
                label: Some("post"),
                layout: &self.layout,
                entries: &[
                    w::BindGroupEntry {
                        binding: 0,
                        resource: w::BindingResource::TextureView(source),
                    },
                    w::BindGroupEntry {
                        binding: 1,
                        resource: w::BindingResource::Sampler(&self.sampler),
                    },
                    w::BindGroupEntry {
                        binding: 2,
                        resource: w::BindingResource::TextureView(bloom),
                    },
                    w::BindGroupEntry {
                        binding: 3,
                        resource: self.setup.as_entire_binding(),
                    },
                ],
            })
        };
        // The second picture is only used at the end. The scene is never a target here, so it may stand in.
        self.groups = std::iter::once(scene)
            .chain(&self.chain)
            .map(|v| group(v, scene))
            .collect();
        self.last = Some(group(scene, &self.chain[0]));
    }

    pub fn bloom(
        &self,
        enc: &mut w::CommandEncoder,
        timer: &mut Option<super::timer::Timer>,
    ) {
        let total = STEPS * 2 - 1;
        for k in 0..total {
            let going_down = k < STEPS;
            // Down through every size, then up again to the largest.
            let (from, to) = if going_down {
                (k, k)
            } else {
                (total - k + 1, total - k - 1)
            };
            let stamps = timer
                .as_mut()
                .and_then(|t| t.stamp(super::timer::BLOOM, k == 0, k == total - 1));
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.chain[to],
                    resolve_target: None,
                    ops: w::Operations {
                        load: if going_down {
                            w::LoadOp::Clear(w::Color::BLACK)
                        } else {
                            w::LoadOp::Load
                        },
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: stamps,
                occlusion_query_set: None,
            });
            pass.set_pipeline(match (going_down, k) {
                (true, 0) => &self.first,
                (true, _) => &self.down,
                _ => &self.up,
            });
            pass.set_blend_constant(w::Color {
                r: 0.6,
                g: 0.6,
                b: 0.6,
                a: 0.6,
            });
            pass.set_bind_group(0, &self.groups[from], &[]);
            pass.draw(0..3, 0..1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn develop(
        &self,
        queue: &w::Queue,
        enc: &mut w::CommandEncoder,
        target: &w::TextureView,
        size: [u32; 2],
        look: &Look,
        night: f32,
        time: f32,
        stamps: Option<w::RenderPassTimestampWrites>,
    ) {
        // Warmer or colder, and as bright as before.
        let tint = glam::Vec3::new(0.16, 0.01, -0.24) * look.warmth.clamp(-1., 1.);
        let balance = tint.exp() / tint.exp().dot(glam::Vec3::new(0.2126, 0.7152, 0.0722));
        queue.write_buffer(
            &self.setup,
            0,
            bytemuck::cast_slice(&[
                look.bloom,
                look.sharpen,
                look.vignette,
                time.fract(),
                night,
                self.encode as u8 as f32,
                size[0] as f32,
                size[1] as f32,
                balance.x,
                balance.y,
                balance.z,
                look.contrast,
                look.saturation,
                0.,
                0.,
                0.,
            ]),
        );
        let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("finish"),
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: w::Operations {
                    load: w::LoadOp::Clear(w::Color::BLACK),
                    store: w::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: stamps,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.develop);
        pass.set_bind_group(0, self.last.as_ref().expect("resize comes first"), &[]);
        pass.draw(0..3, 0..1);
    }
}
