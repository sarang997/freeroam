//! A single light-space depth tile only for nearby conifers. Terrain has its
//! own long-range horizon field. Neither pass needs a per-tree CPU list.
use super::{w, TREE_SIDE};

const SIZE: u32 = 2048;
const FORMAT: w::TextureFormat = w::TextureFormat::Depth16Unorm;
pub(super) struct Shadows {
    depth: w::TextureView,
    pipeline: w::RenderPipeline,
    pub layout: w::BindGroupLayout,
    pub group: w::BindGroup,
}
impl Shadows {
    pub fn new(d: &w::Device, world: &w::BindGroupLayout, shader: &w::ShaderModule) -> Self {
        let depth = d
            .create_texture(&w::TextureDescriptor {
                label: Some("conifer depth"),
                size: w::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: FORMAT,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let sampler = d.create_sampler(&w::SamplerDescriptor {
            compare: Some(w::CompareFunction::LessEqual),
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("canopy shadows"),
            entries: &[
                w::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: w::ShaderStages::FRAGMENT,
                    count: None,
                    ty: w::BindingType::Texture {
                        sample_type: w::TextureSampleType::Depth,
                        view_dimension: w::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
                w::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: w::ShaderStages::FRAGMENT,
                    count: None,
                    ty: w::BindingType::Sampler(w::SamplerBindingType::Comparison),
                },
            ],
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: w::BindingResource::TextureView(&depth),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let caster = d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[world],
            push_constant_ranges: &[],
        });
        let pipeline = d.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("cast canopy"),
            layout: Some(&caster),
            vertex: w::VertexState {
                module: shader,
                entry_point: Some("shadow_vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: w::PrimitiveState {
                topology: w::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            fragment: Some(w::FragmentState {
                module: shader,
                entry_point: Some("shadow_pixel"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            depth_stencil: Some(w::DepthStencilState {
                format: FORMAT,
                depth_write_enabled: true,
                depth_compare: w::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Self {
            depth,
            pipeline,
            layout,
            group,
        }
    }

    pub fn draw(
        &self,
        enc: &mut w::CommandEncoder,
        world: &w::BindGroup,
        stamp: Option<w::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("canopy shadows"),
            color_attachments: &[],
            depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(w::Operations {
                    load: w::LoadOp::Clear(1.),
                    store: w::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: stamp,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, world, &[]);
        pass.draw(0..4, 0..TREE_SIDE * TREE_SIDE);
    }
}
