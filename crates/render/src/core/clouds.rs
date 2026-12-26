//! A map of the whole sky with its clouds. One is drawn piece by piece over many frames while two finished ones fade
//! into each other, so that clouds with real depth cost next to nothing in each frame.
use super::{noise, Core, HDR};
use wgpu::{self as w, util::DeviceExt};

const SIZE: [u32; 2] = [1536, 448];
/// Frames over which one map is drawn.
const PIECES: u32 = 64;

pub struct Clouds {
    pub views: [w::TextureView; 3],
    billows: w::BindGroup,
    setup: w::Buffer,
    pipeline: w::RenderPipeline,
    /// Which map is being drawn. The one after it is the older of the two finished ones.
    drawing: usize,
    piece: u32,
    whole: bool,
    drift: [f32; 2],
}

impl Clouds {
    pub fn views(d: &w::Device) -> [w::TextureView; 3] {
        std::array::from_fn(|_| {
            d.create_texture(&w::TextureDescriptor {
                label: Some("clouds"),
                size: w::Extent3d {
                    width: SIZE[0],
                    height: SIZE[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: HDR,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
        })
    }

    pub fn new(core: &Core, views: [w::TextureView; 3]) -> Self {
        let d = &core.device;
        let side = 80;
        let billows = d.create_texture_with_data(
            &core.queue,
            &w::TextureDescriptor {
                label: Some("billows"),
                size: w::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: side,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D3,
                format: w::TextureFormat::Rg8Unorm,
                usage: w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            w::util::TextureDataOrder::LayerMajor,
            &noise::billows(side as usize),
        );
        let setup = d.create_buffer(&w::BufferDescriptor {
            label: Some("clouds"),
            size: 32,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("clouds"),
            entries: &[
                w::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Texture {
                        sample_type: w::TextureSampleType::Float { filterable: true },
                        view_dimension: w::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                w::BindGroupLayoutEntry {
                    binding: 1,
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
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("clouds"),
            layout: &layout,
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: w::BindingResource::TextureView(
                        &billows.create_view(&Default::default()),
                    ),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: setup.as_entire_binding(),
                },
            ],
        });
        let module = core.shader("clouds", &[include_str!("clouds.wgsl")]);
        let pipeline = d.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("clouds"),
            layout: Some(&d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[&core.frame_layout, &layout],
                push_constant_ranges: &[],
            })),
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("corner"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("march"),
                compilation_options: Default::default(),
                targets: &[Some(HDR.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Self {
            views,
            billows: group,
            setup,
            pipeline,
            drawing: 0,
            piece: 0,
            whole: true,
            drift: [0.; 2],
        }
    }

    /// Draws the whole sky at once in the next frame, after a jump in time or weather.
    pub fn renew(&mut self) {
        self.whole = true;
    }

    /// Which of the three bind groups of the frame is right, and how far the newer map has faded in.
    pub fn shown(&self) -> (usize, f32) {
        let share = self.piece as f32 / PIECES as f32;
        (self.drawing, if self.whole { 1. } else { share })
    }

    /// `cover` says how much of the sky is cloudy, and `night` how far the last glow of the sun has gone.
    pub fn draw(
        &mut self,
        queue: &w::Queue,
        enc: &mut w::CommandEncoder,
        groups: &[w::BindGroup; 3],
        drift: [f32; 2],
        [cover, night]: [f32; 2],
        stamps: Option<w::RenderPassTimestampWrites>,
    ) {
        if self.piece == 0 || self.whole {
            // Every piece of one map has to show the same moment.
            self.drift = drift;
            let density = 0.0042 + 0.0045 * cover;
            let ease = |a: f32, b: f32| {
                let t = ((cover - a) / (b - a)).clamp(0., 1.);
                t * t * (3. - 2. * t)
            };
            // By day clouds are heaped up. On a clear night they have sunk away, and only ice clouds stay high above.
            let presence = 1. - night * (1. - ease(0.42, 0.72));
            let wisps = night * (0.32 + 0.9 * cover).min(1.) * (1. - ease(0.6, 0.9));
            queue.write_buffer(
                &self.setup,
                0,
                bytemuck::cast_slice(&[density, 0., drift[0], drift[1], 0.37, presence, wisps, 0.]),
            );
        }
        // After a jump both finished maps are drawn anew, so that nothing of the old sky fades through.
        let targets: &[usize] = if self.whole { &[1, 2] } else { &[0] };
        let mut stamps = stamps;
        for &t in targets {
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("clouds"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.views[(self.drawing + t) % 3],
                    resolve_target: None,
                    ops: w::Operations {
                        load: if self.whole {
                            w::LoadOp::Clear(w::Color::TRANSPARENT)
                        } else {
                            w::LoadOp::Load
                        },
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: stamps.take(),
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            // A map that is drawn must not be bound at the same time.
            pass.set_bind_group(0, &groups[(self.drawing + t) % 3], &[]);
            pass.set_bind_group(1, &self.billows, &[]);
            if !self.whole {
                let (a, b) = (
                    SIZE[0] * self.piece / PIECES,
                    SIZE[0] * (self.piece + 1) / PIECES,
                );
                pass.set_scissor_rect(a, 0, b - a, SIZE[1]);
            }
            pass.draw(0..3, 0..1);
        }
        if self.whole {
            self.whole = false;
            self.piece = 0;
        } else {
            self.piece += 1;
            if self.piece == PIECES {
                self.piece = 0;
                self.drawing = (self.drawing + 1) % 3;
            }
        }
    }
}
