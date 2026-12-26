//! Pipelines all look alike but for a few choices.
use super::{Core, DEPTH, HDR, SAMPLES, SHADOW};
use wgpu as w;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Solid things.
    Opaque,
    /// Leaves, wires and fences. Alpha becomes a share of the four samples.
    Cutout,
    /// See-through, sorted by the layer. `finish` still applies.
    Blend,
    /// Light on top of what is there: glare, sparks.
    Add,
    /// Into a shadow map. The vertex shader is the same as for the picture.
    Shadow,
    /// Behind everything.
    Sky,
}

pub struct Paint<'a> {
    pub label: &'a str,
    pub shader: &'a w::ShaderModule,
    pub vertex: &'a str,
    /// Shadows of solid things need none.
    pub fragment: Option<&'a str>,
    /// Bind groups from number 1 on.
    pub groups: &'a [&'a w::BindGroupLayout],
    pub buffers: &'a [w::VertexBufferLayout<'a>],
    pub kind: Kind,
    pub cull: Option<w::Face>,
    pub topology: w::PrimitiveTopology,
}

impl<'a> Paint<'a> {
    pub fn new(label: &'a str, shader: &'a w::ShaderModule, kind: Kind) -> Self {
        Self {
            label,
            shader,
            vertex: "vertex",
            fragment: if kind == Kind::Shadow {
                None
            } else {
                Some("fragment")
            },
            groups: &[],
            buffers: &[],
            kind,
            cull: Some(w::Face::Back),
            topology: w::PrimitiveTopology::TriangleList,
        }
    }
}

impl Core {
    /// Compiles a shader with the common part in front of it.
    pub fn shader(&self, label: &str, parts: &[&str]) -> w::ShaderModule {
        let mut source = String::from(include_str!("common.wgsl"));
        for p in parts {
            source.push('\n');
            source.push_str(p);
        }
        let module = w::ShaderModuleDescriptor {
            label: Some(label),
            source: w::ShaderSource::Wgsl(source.into()),
        };
        // SAFETY: every shader is part of this program. All loops end and all indices are in range, so the guards that
        // are meant for pages from the web may go. They write to memory in every turn of every loop, which made the
        // shadow lookup alone cost three milliseconds.
        unsafe {
            self.device
                .create_shader_module_trusted(module, w::ShaderRuntimeChecks::unchecked())
        }
    }

    pub fn pipeline(&self, p: &Paint) -> w::RenderPipeline {
        let shadow = p.kind == Kind::Shadow;
        let mut groups = vec![if shadow {
            &self.shadow_layout
        } else {
            &self.frame_layout
        }];
        groups.extend_from_slice(p.groups);
        let layout = self
            .device
            .create_pipeline_layout(&w::PipelineLayoutDescriptor {
                label: Some(p.label),
                bind_group_layouts: &groups,
                push_constant_ranges: &[],
            });
        let blend = match p.kind {
            Kind::Blend => Some(w::BlendState::ALPHA_BLENDING),
            Kind::Add => Some(w::BlendState {
                color: w::BlendComponent {
                    src_factor: w::BlendFactor::One,
                    dst_factor: w::BlendFactor::One,
                    operation: w::BlendOperation::Add,
                },
                alpha: w::BlendComponent::OVER,
            }),
            _ => None,
        };
        let colour = [Some(w::ColorTargetState {
            format: HDR,
            blend,
            write_mask: w::ColorWrites::ALL,
        })];
        let bias = if shadow {
            w::DepthBiasState {
                constant: 1,
                slope_scale: 1.6,
                clamp: 0.01,
            }
        } else {
            Default::default()
        };
        self.device
            .create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some(p.label),
                layout: Some(&layout),
                vertex: w::VertexState {
                    module: p.shader,
                    entry_point: Some(p.vertex),
                    compilation_options: Default::default(),
                    buffers: p.buffers,
                },
                fragment: p.fragment.map(|entry| w::FragmentState {
                    module: p.shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: if shadow { &[] } else { &colour },
                }),
                primitive: w::PrimitiveState {
                    topology: p.topology,
                    front_face: w::FrontFace::Ccw,
                    cull_mode: p.cull,
                    // Whatever stands nearer to the sun than the map begins still casts its shadow.
                    unclipped_depth: shadow,
                    ..Default::default()
                },
                depth_stencil: Some(w::DepthStencilState {
                    format: if shadow { SHADOW } else { DEPTH },
                    depth_write_enabled: matches!(
                        p.kind,
                        Kind::Opaque | Kind::Cutout | Kind::Shadow
                    ),
                    // Shadow maps run from 0 at the light. The picture is reversed.
                    depth_compare: if shadow {
                        w::CompareFunction::LessEqual
                    } else {
                        w::CompareFunction::GreaterEqual
                    },
                    stencil: Default::default(),
                    bias,
                }),
                multisample: w::MultisampleState {
                    count: if shadow { 1 } else { SAMPLES },
                    mask: !0,
                    alpha_to_coverage_enabled: p.kind == Kind::Cutout,
                },
                multiview: None,
                cache: None,
            })
    }
}
