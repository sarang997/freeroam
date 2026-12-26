//! Same Metal scene pass for desktop, regression images and flight benchmark.
mod hull;
mod shadows;
mod textures;
mod timer;
use crate::{
    lod::{self, Patch, Selection},
    scene::{Scene, View},
    terrain::{Atlas, Terrain},
};
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use wgpu::{self as w, util::DeviceExt};

pub const TREE_SIDE: u32 = 440;
pub const COLOR: w::TextureFormat = w::TextureFormat::Rgba8Unorm;
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;
pub fn instance() -> w::Instance {
    w::Instance::new(&w::InstanceDescriptor {
        backends: w::Backends::METAL,
        ..Default::default()
    })
}

pub struct Gpu {
    pub adapter: w::Adapter,
    pub device: w::Device,
    pub queue: w::Queue,
    pub name: String,
}
impl Gpu {
    pub fn new(instance: &w::Instance, surface: Option<&w::Surface>) -> Result<Self> {
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))
        .context("No compatible Metal adapter")?;
        let required_features =
            w::Features::POLYGON_MODE_LINE | (adapter.features() & w::Features::TIMESTAMP_QUERY);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &w::DeviceDescriptor {
                label: Some("Switchback"),
                required_features,
                ..Default::default()
            },
            None,
        ))?;
        let name = adapter.get_info().name;
        eprintln!(
            "Metal / {name} / timestamps {}",
            required_features.contains(w::Features::TIMESTAMP_QUERY)
        );
        Ok(Self {
            adapter,
            device,
            queue,
            name,
        })
    }
    pub fn encoder(&self) -> w::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }
}
pub struct Target {
    pub w: u32,
    pub h: u32,
    pub color: w::Texture,
    pub view: w::TextureView,
    depth: w::TextureView,
}
impl Target {
    /// Our shaders produce display values. egui expects to sample linear
    /// light before its own display transform, so use a matching sRGB view.
    pub fn for_display(&self) -> w::TextureView {
        self.color.create_view(&w::TextureViewDescriptor {
            format: Some(w::TextureFormat::Rgba8UnormSrgb),
            ..Default::default()
        })
    }

    pub fn new(device: &w::Device, w: u32, h: u32) -> Self {
        let plane = |label, format, extra| {
            device.create_texture(&w::TextureDescriptor {
                label: Some(label),
                size: w::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                format,
                dimension: w::TextureDimension::D2,
                sample_count: 1,
                mip_level_count: 1,
                usage: w::TextureUsages::RENDER_ATTACHMENT | extra,
                view_formats: if format == COLOR {
                    &[w::TextureFormat::Rgba8UnormSrgb]
                } else {
                    &[]
                },
            })
        };
        let color = plane(
            "landscape",
            COLOR,
            w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_SRC,
        );
        let depth =
            plane("reverse Z", DEPTH, w::TextureUsages::empty()).create_view(&Default::default());
        Self {
            w,
            h,
            view: color.create_view(&Default::default()),
            color,
            depth,
        }
    }
}
#[repr(C)]
#[derive(Pod, Zeroable, Clone, Copy)]
struct Frame {
    vp: [[f32; 4]; 4],
    inverse_vp: [[f32; 4]; 4],
    eye: [f32; 4],
    bounds: [f32; 4],
    sun: [f32; 4],
    climate: [f32; 4],
    lod: [f32; 4],
    mode: [f32; 4],
}
pub struct Renderer {
    shadows: shadows::Shadows,
    stones: w::RenderPipeline,
    rock_indices: w::Buffer,
    rock_vertices: w::Buffer,
    rock_count: u32,
    trees: w::RenderPipeline,
    sky: w::RenderPipeline,
    land: w::RenderPipeline,
    wire: w::RenderPipeline,
    globals: w::Buffer,
    patches: w::Buffer,
    indices: w::Buffer,
    group: w::BindGroup,
    pub selection: Selection,
    pub timer: Option<timer::Timer>,
}
impl Renderer {
    pub fn new(g: &Gpu, t: Atlas) -> Self {
        let d = &g.device;
        let shader = d.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("mountain landscape"),
            source: w::ShaderSource::Wgsl(
                concat!(
                    include_str!("atmosphere.wgsl"),
                    "\n",
                    include_str!("water.wgsl"),
                    "\n",
                    include_str!("terrain.wgsl"),
                    "\n",
                    include_str!("forest.wgsl"),
                    "\n",
                    include_str!("shadows.wgsl"),
                    "\n",
                    include_str!("scree.wgsl")
                )
                .into(),
            ),
        });
        let buffer = |label, size, usage| {
            d.create_buffer(&w::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let globals = buffer(
            "camera and light",
            std::mem::size_of::<Frame>() as u64,
            w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        );
        let patches = buffer(
            "visible patches",
            (std::mem::size_of::<Patch>() * lod::MAX_PATCHES) as u64,
            w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
        );
        let indices = d.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("shared patch"),
            contents: bytemuck::cast_slice(&lod::indices()),
            usage: w::BufferUsages::INDEX,
        });
        let (layout, group) = textures::bind(g, &t, &globals);
        let shadows = shadows::Shadows::new(d, &layout, &shader);
        let pipeline_layout = d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout, &shadows.layout],
            push_constant_ranges: &[],
        });
        let (vertices, triangles) = hull::mesh();
        let rock_vertices = d.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("boulder hull"),
            contents: bytemuck::cast_slice(&vertices),
            usage: w::BufferUsages::VERTEX,
        });
        let rock_indices = d.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("boulder triangles"),
            contents: bytemuck::cast_slice(&triangles),
            usage: w::BufferUsages::INDEX,
        });
        enum Layer {
            Scree,
            Terrain,
            Sky,
            Wire,
            Pines,
        }
        let make = |layer: Layer| {
            let (label, vertex, fragment) = match layer {
                Layer::Pines => ("trees", "pine_vertex", "pine_pixel"),
                Layer::Sky => ("atmosphere", "sky_vertex", "sky_pixel"),
                Layer::Scree => ("scree", "stone_vertex", "stone_pixel"),
                Layer::Terrain | Layer::Wire => ("terrain", "terrain_vertex", "terrain_pixel"),
            };
            let sky = matches!(layer, Layer::Sky);
            let wire = matches!(layer, Layer::Wire);
            let trees = matches!(layer, Layer::Pines);
            let scree = matches!(layer, Layer::Scree);
            let attributes = if scree {
                w::vertex_attr_array![0=>Float32x3]
            } else {
                w::vertex_attr_array![0=>Float32x4]
            };
            let buffers = [w::VertexBufferLayout {
                array_stride: if scree { 12 } else { 16 },
                step_mode: if scree {
                    w::VertexStepMode::Vertex
                } else {
                    w::VertexStepMode::Instance
                },
                attributes: &attributes,
            }];
            d.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: w::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: if trees || sky { &[] } else { &buffers },
                    compilation_options: Default::default(),
                },
                primitive: w::PrimitiveState {
                    topology: if trees {
                        w::PrimitiveTopology::TriangleStrip
                    } else {
                        w::PrimitiveTopology::TriangleList
                    },
                    polygon_mode: if wire {
                        w::PolygonMode::Line
                    } else {
                        w::PolygonMode::Fill
                    },
                    ..Default::default()
                },
                depth_stencil: Some(w::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !sky,
                    depth_compare: if sky {
                        w::CompareFunction::Equal
                    } else {
                        w::CompareFunction::Greater
                    },
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
                fragment: Some(w::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &[Some(COLOR.into())],
                    compilation_options: Default::default(),
                }),
            })
        };
        Self {
            trees: make(Layer::Pines),
            stones: make(Layer::Scree),
            rock_indices,
            rock_vertices,
            rock_count: triangles.len() as u32,
            sky: make(Layer::Sky),
            land: make(Layer::Terrain),
            wire: make(Layer::Wire),
            shadows,
            patches,
            globals,
            indices,
            group,
            selection: Selection::default(),
            timer: timer::Timer::new(g),
        }
    }
    pub fn draw(
        &mut self,
        g: &Gpu,
        t: &Terrain,
        s: &Scene,
        target: &Target,
        encoder: &mut w::CommandEncoder,
    ) {
        let c = &s.camera;
        let aspect = target.w as f32 / target.h as f32;
        let vp = c.matrix(aspect);
        let angle = (s.hour - 6.) * std::f32::consts::PI / 12.;
        let (y, x) = angle.sin_cos();
        let lighting = ((y + 0.17) * 5.).clamp(0., 1.);
        let extent = t.extent();
        let globals = Frame {
            vp: vp.to_cols_array_2d(),
            inverse_vp: vp.inverse().to_cols_array_2d(),
            eye: c.pos.extend((c.pos.y - t.range.1).max(0.)).to_array(),
            bounds: [t.origin.x, t.origin.y, extent.x, extent.y],
            sun: [x, y, 0., lighting],
            climate: [s.haze, s.clouds, s.snow / 5., s.seconds],
            lod: [
                lod::MORPH_START,
                lod::MORPH_END,
                s.quality,
                lod::GRID as f32,
            ],
            mode: [
                s.view as u8 as f32,
                TREE_SIDE as f32,
                s.mist,
                (s.trees && c.pos.y < 2110.) as u8 as f32,
            ],
        };
        self.selection.select(t, c, aspect, s.quality);
        g.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        if !self.selection.patches.is_empty() {
            g.queue.write_buffer(
                &self.patches,
                0,
                bytemuck::cast_slice(&self.selection.patches),
            );
        }
        let mut stamps = self.timer.as_mut().and_then(|q| q.begin(g));
        let wooded = s.view == View::Landscape && s.trees && c.pos.y < 2110.;
        if wooded && y > 0. {
            // Measure from the first pass start through the last pass end.
            let begin = stamps.as_mut().map(|s| w::RenderPassTimestampWrites {
                query_set: s.query_set,
                beginning_of_pass_write_index: s.beginning_of_pass_write_index.take(),
                end_of_pass_write_index: None,
            });
            self.shadows.draw(encoder, &self.group, begin);
        }
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::BLACK),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamps,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_bind_group(1, &self.shadows.group, &[]);
            pass.set_pipeline(if s.view == View::Wire {
                &self.wire
            } else {
                &self.land
            });
            pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint16);
            pass.set_vertex_buffer(0, self.patches.slice(..));
            pass.draw_indexed(
                0..lod::GRID * lod::GRID * 6,
                0,
                0..self.selection.patches.len() as u32,
            );
            if s.view == View::Landscape && c.pos.y < t.range.1 + 405. {
                pass.set_pipeline(&self.stones);
                pass.set_vertex_buffer(0, self.rock_vertices.slice(..));
                pass.set_index_buffer(self.rock_indices.slice(..), w::IndexFormat::Uint16);
                pass.draw_indexed(0..self.rock_count, 0, 0..112 * 112);
            }
            if wooded {
                pass.set_pipeline(&self.trees);
                pass.draw(0..4, 0..TREE_SIDE * TREE_SIDE);
            }
            pass.set_pipeline(&self.sky);
            pass.draw(0..3, 0..1);
        }
        if let Some(timer) = self.timer.as_ref() {
            timer.resolve(encoder);
        }
    }
    pub fn submit(&mut self, g: &Gpu, encoder: w::CommandEncoder) {
        g.queue.submit(Some(encoder.finish()));
        if let Some(timer) = self.timer.as_mut() {
            timer.read(&g.queue);
        }
    }
    pub fn latest(&self) -> Option<(u64, f32)> {
        self.timer.as_ref().and_then(|q| q.latest)
    }
}
