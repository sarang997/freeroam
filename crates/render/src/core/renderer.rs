//! One frame, from the state of the world to a picture.
use super::{
    camera::planes_of,
    clouds::Clouds,
    lights::{LightGrid, CELL, GRID},
    meter::Meter,
    night::{Night, NightSky, Veils},
    noise,
    pipeline::{Kind, Paint},
    post::{Look, Post},
    shadows::Shadows,
    texture::{mip_chain, Mips},
    timer::{self, PassTimes, Timer},
    Air, Camera, Daylight, Gpu, Lamps, View, CASCADES, DEPTH, HDR, SAMPLES,
};
use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Mat4, Vec3, Vec4};
use wgpu as w;

/// Texels along one side of a shade map, and layers of it: near and far.
pub const SHADE_SIDE: u32 = 512;
/// Patterns in the world repeat after this many metres, and clocks after as many seconds.
const WRAP: f64 = 4096.;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Lines that are drawn for each line on screen.
    pub scale: f32,
    /// Fixed once the renderer has been made.
    pub shadow_size: u32,
    /// Multiplies the distances at which things lose detail.
    pub detail: f32,
    pub look: Look,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scale: 1.,
            shadow_size: 2048,
            detail: 1.,
            look: Look::default(),
        }
    }
}

/// Where the shade maps lie, and how far time has moved between their two moments.
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    /// World position of the middle sample of the near and the far map.
    pub middle: [DVec2; 2],
    /// Metres between samples.
    pub step: [f64; 2],
    pub phase: f32,
}

impl Default for Shade {
    fn default() -> Self {
        Self {
            middle: [DVec2::ZERO; 2],
            step: [12., 64.],
            phase: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Headlamps {
    pub at: DVec3,
    pub toward: Vec3,
    pub power: f32,
    /// How far high beam is on, from 0 to 1.
    pub high: f32,
}

/// The nearest mouths of tunnels, as the shaders take them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bores {
    /// Place in the world and half the width of the opening, which is 0 where there is none.
    pub at: [(DVec3, f32); 4],
    /// The way out along X and Z, metres of ground to cut away behind the portal, and how the tunnel bends.
    pub way: [Vec4; 4],
    /// How steeply the road rises on its way out.
    pub climb: Vec4,
    /// Metres from each to the other end of its tunnel.
    pub long: Vec4,
    /// Metres from the eye to the nearer end of the tunnel that it is in. Then the ends of that tunnel come first.
    pub inside: Option<f32>,
}

impl Bores {
    /// Whether the open is so far away that the sun need not throw shadows.
    fn deep(&self) -> bool {
        self.inside.is_some_and(|d| d > 260.)
    }
}

/// Everything about the world that the core needs to know. Layers are told the rest by the game.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameState {
    pub camera: Camera,
    pub focus: DVec3,
    pub time: f64,
    pub dt: f32,
    pub hour: f32,
    pub air: Air,
    /// How brightly lightning shows at this moment.
    pub flash: f32,
    /// The tunnel mouths around, and whether the eye is inside one.
    pub bores: Bores,
    /// How far the eye has got used to the light, times the exposure of the hour. 1 is neutral, 0 counts as 1.
    pub exposure: f32,
    /// Multiplies light that does not come straight from the sun. 0 counts as 1.
    pub ambient: f32,
    pub headlamps: Option<Headlamps>,
    pub night: Night,
    pub shade: Shade,
}

/// Something that can be seen. The core calls these in order, once in each frame.
pub trait Layer {
    /// Uploads what this frame needs, chooses what is visible, and lights its lamps.
    fn prepare(&mut self, core: &Core, view: &View, lamps: &mut Lamps);
    /// Work for the graphics card before anything is drawn.
    fn compute(&self, _pass: &mut w::ComputePass) {}
    /// Draws into shadow map `cascade`. Group 0 holds the frame as seen from the light.
    fn cast(&self, _pass: &mut w::RenderPass, _cascade: usize) {}
    /// Draws what is solid.
    fn draw(&self, _pass: &mut w::RenderPass) {}
    /// Draws what is see-through, after everything solid and the sky.
    fn blend(&self, _pass: &mut w::RenderPass) {}
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    clip_from_rel: Mat4,
    rel_from_clip: Mat4,
    cascades: [Mat4; CASCADES],
    texels: Vec4,
    eye: Vec4,
    gaze: Vec4,
    caster: Vec4,
    sun: Vec4,
    sunlight: Vec4,
    above: Vec4,
    below: Vec4,
    top: Vec4,
    edge: Vec4,
    glow: Vec4,
    air: Vec4,
    deck: Vec4,
    drift: Vec4,
    ground: Vec4,
    more: Vec4,
    shade_at: Vec4,
    shade_of: Vec4,
    focus: Vec4,
    lamp_at: Vec4,
    lamp_to: Vec4,
    grid: Vec4,
    size: Vec4,
    around: Vec4,
    bore_at: [Vec4; 4],
    bore_way: [Vec4; 4],
    bore_climb: Vec4,
    bore_long: Vec4,
}
/// Room for one copy of the frame. Copies are chosen by offset, which has to be a multiple of 256.
const STRIDE: u64 = 1024;
const _: () = assert!(std::mem::size_of::<Frame>() as u64 <= STRIDE);

/// What layers share: the card, the layouts of group 0, and ways to make things.
pub struct Core {
    pub device: w::Device,
    pub queue: w::Queue,
    pub name: String,
    /// Group 0 of everything that is drawn into the picture.
    pub frame_layout: w::BindGroupLayout,
    /// Group 0 while drawing shadows: the same frame, from the light, without the maps that are being drawn.
    pub shadow_layout: w::BindGroupLayout,
    /// For layers that skip a group, which has to be bound all the same.
    pub empty_layout: w::BindGroupLayout,
    pub empty: w::BindGroup,
    /// Repeats, with four-fold anisotropy, for surfaces seen at a low angle.
    pub repeat: w::Sampler,
    pub clamp: w::Sampler,
    pub settings: Settings,
}

struct Targets {
    size: [u32; 2],
    colour: w::TextureView,
    depth: w::TextureView,
    scene: w::TextureView,
}

pub struct Renderer {
    pub core: Core,
    shadows: Shadows,
    clouds: Clouds,
    lights: LightGrid,
    lamps: Lamps,
    post: Post,
    meter: Meter,
    timer: Option<Timer>,
    frame: w::Buffer,
    /// One for each way in which the three maps of the sky can be bound.
    groups: [w::BindGroup; 3],
    shadow_group: w::BindGroup,
    shade: w::Texture,
    sky: w::RenderPipeline,
    night: NightSky,
    targets: Option<Targets>,
    number: u64,
    drift: glam::Vec2,
    last: Option<(Vec3, Air)>,
    /// Of the frame that was drawn last.
    pub view: Option<View>,
}

fn sampler(d: &w::Device, label: &str, mode: w::AddressMode, anisotropy: u16) -> w::Sampler {
    d.create_sampler(&w::SamplerDescriptor {
        label: Some(label),
        address_mode_u: mode,
        address_mode_v: mode,
        address_mode_w: mode,
        mag_filter: w::FilterMode::Linear,
        min_filter: w::FilterMode::Linear,
        mipmap_filter: w::FilterMode::Linear,
        anisotropy_clamp: anisotropy,
        ..Default::default()
    })
}

impl Renderer {
    pub fn new(gpu: Gpu, target: w::TextureFormat, settings: Settings) -> Result<Self> {
        let d = &gpu.device;
        let both = w::ShaderStages::VERTEX_FRAGMENT;
        let picture = |binding, sample_type, view_dimension, visibility| w::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: w::BindingType::Texture {
                sample_type,
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let sampling = |binding, kind| w::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: w::BindingType::Sampler(kind),
            count: None,
        };
        let storage = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: w::BindingType::Buffer {
                ty: w::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let uniform = |moves| w::BindGroupLayoutEntry {
            binding: 0,
            visibility: both,
            ty: w::BindingType::Buffer {
                ty: w::BufferBindingType::Uniform,
                has_dynamic_offset: moves,
                min_binding_size: None,
            },
            count: None,
        };
        let float = w::TextureSampleType::Float { filterable: true };
        use w::TextureViewDimension::{D2, D2Array};
        let filtering = w::SamplerBindingType::Filtering;
        let frame_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform(false),
                picture(1, w::TextureSampleType::Depth, D2Array, both),
                sampling(2, w::SamplerBindingType::Comparison),
                picture(3, float, D2Array, both),
                sampling(4, filtering),
                sampling(5, filtering),
                picture(6, float, D2, both),
                storage(7),
                storage(8),
                picture(9, float, D2, both),
                picture(10, float, D2, both),
            ],
        });
        let shadow_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("frame from the light"),
            entries: &[
                uniform(true),
                sampling(4, filtering),
                sampling(5, filtering),
                picture(6, float, D2, both),
            ],
        });
        let empty_layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("nothing"),
            entries: &[],
        });
        let core = Core {
            empty: d.create_bind_group(&w::BindGroupDescriptor {
                label: Some("nothing"),
                layout: &empty_layout,
                entries: &[],
            }),
            repeat: sampler(d, "repeat", w::AddressMode::Repeat, 4),
            clamp: sampler(d, "clamp", w::AddressMode::ClampToEdge, 1),
            frame_layout,
            shadow_layout,
            empty_layout,
            settings,
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            name: gpu.name.clone(),
        };
        let noise = Self::noise(&core);
        let shadows = Shadows::new(d, settings.shadow_size);
        let lights = LightGrid::new(d);
        let sky_maps = Clouds::views(d);
        let clouds = Clouds::new(&core, sky_maps);
        let frame = d.create_buffer(&w::BufferDescriptor {
            label: Some("frame"),
            size: STRIDE * (1 + CASCADES as u64),
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shade = d.create_texture(&w::TextureDescriptor {
            label: Some("shade of the mountains"),
            size: w::Extent3d {
                width: SHADE_SIDE,
                height: SHADE_SIDE,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let shade_view = shade.create_view(&w::TextureViewDescriptor {
            dimension: Some(D2Array),
            ..Default::default()
        });
        let compare = d.create_sampler(&w::SamplerDescriptor {
            label: Some("shadow"),
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            compare: Some(w::CompareFunction::LessEqual),
            ..Default::default()
        });
        let one = |binding| w::BindGroupEntry {
            binding,
            resource: w::BindingResource::Buffer(w::BufferBinding {
                buffer: &frame,
                offset: 0,
                size: std::num::NonZeroU64::new(std::mem::size_of::<Frame>() as u64),
            }),
        };
        let tex = |binding, view| w::BindGroupEntry {
            binding,
            resource: w::BindingResource::TextureView(view),
        };
        let smp = |binding, s| w::BindGroupEntry {
            binding,
            resource: w::BindingResource::Sampler(s),
        };
        let groups = std::array::from_fn(|i| {
            // While map `i` is drawn, the one after it is the older of the two that are shown.
            d.create_bind_group(&w::BindGroupDescriptor {
                label: Some("frame"),
                layout: &core.frame_layout,
                entries: &[
                    one(0),
                    tex(1, &shadows.array),
                    smp(2, &compare),
                    tex(3, &shade_view),
                    smp(4, &core.clamp),
                    smp(5, &core.repeat),
                    tex(6, &noise),
                    w::BindGroupEntry {
                        binding: 7,
                        resource: lights.lamps.as_entire_binding(),
                    },
                    w::BindGroupEntry {
                        binding: 8,
                        resource: lights.cells.as_entire_binding(),
                    },
                    tex(9, &clouds.views[(i + 2) % 3]),
                    tex(10, &clouds.views[(i + 1) % 3]),
                ],
            })
        });
        let shadow_group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("frame from the light"),
            layout: &core.shadow_layout,
            entries: &[
                one(0),
                smp(4, &core.clamp),
                smp(5, &core.repeat),
                tex(6, &noise),
            ],
        });
        let module = core.shader("sky", &[include_str!("night.wgsl"), include_str!("sky.wgsl")]);
        let night = NightSky::new(&core);
        let sky = core.pipeline(&Paint {
            vertex: "corner",
            fragment: Some("paint"),
            cull: None,
            groups: &[&night.layout],
            ..Paint::new("sky", &module, Kind::Sky)
        });
        let out = Self {
            post: Post::new(&gpu, target),
            meter: Meter::new(),
            timer: Timer::new(&gpu),
            core,
            shadows,
            clouds,
            lights,
            lamps: Lamps::default(),
            frame,
            groups,
            shadow_group,
            shade,
            sky,
            night,
            targets: None,
            number: 0,
            drift: glam::Vec2::ZERO,
            last: None,
            view: None,
        };
        // Until the mountains have been measured everything lies in the open.
        for layer in 0..2 {
            out.write_shade(layer, &[255, 255, 255, 0].repeat((SHADE_SIDE * SHADE_SIDE) as usize));
        }
        Ok(out)
    }

    fn noise(core: &Core) -> w::TextureView {
        let side = 512u32;
        let levels = mip_chain(
            &noise::flat(side as usize),
            side,
            side,
            false,
            Mips::Average,
        );
        let texture = core.device.create_texture(&w::TextureDescriptor {
            label: Some("noise"),
            size: w::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (i, data) in levels.iter().enumerate() {
            let side = side >> i;
            core.queue.write_texture(
                w::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: i as u32,
                    origin: w::Origin3d::ZERO,
                    aspect: w::TextureAspect::All,
                },
                data,
                w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: None,
                },
                w::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
        texture.create_view(&Default::default())
    }

    /// Four bytes a sample: sunlight now, sunlight later, open sky, light from windows. Layer 0 is the near map.
    pub fn write_shade(&self, layer: u32, data: &[u8]) {
        self.core.queue.write_texture(
            w::TexelCopyTextureInfo {
                texture: &self.shade,
                mip_level: 0,
                origin: w::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: w::TextureAspect::All,
            },
            data,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SHADE_SIDE * 4),
                rows_per_image: None,
            },
            w::Extent3d {
                width: SHADE_SIDE,
                height: SHADE_SIDE,
                depth_or_array_layers: 1,
            },
        );
    }

    /// How bright the ground in the picture is before `FrameState::exposure`, a few frames ago.
    pub fn seen(&self) -> Option<f32> {
        self.meter.latest
    }

    /// Milliseconds on the graphics card, of the latest frame that was measured.
    pub fn times(&self) -> Option<PassTimes> {
        self.timer.as_ref().and_then(|t| t.latest)
    }

    /// Frames between one measurement and the next.
    pub fn measure_every(&mut self, frames: u64) {
        if let Some(t) = &mut self.timer {
            t.every = frames.max(1);
        }
    }

    fn resize(&mut self, gpu_size: [u32; 2]) {
        let d = &self.core.device;
        let make = |label, format, samples, usage| {
            d.create_texture(&w::TextureDescriptor {
                label: Some(label),
                size: w::Extent3d {
                    width: gpu_size[0],
                    height: gpu_size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: w::TextureDimension::D2,
                format,
                usage: usage | w::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
        };
        let none = w::TextureUsages::empty();
        let targets = Targets {
            size: gpu_size,
            colour: make("samples", HDR, SAMPLES, none),
            depth: make("depth", DEPTH, SAMPLES, none),
            scene: make("scene", HDR, 1, w::TextureUsages::TEXTURE_BINDING),
        };
        self.post.resize(d, &targets.scene, gpu_size);
        if let Some(t) = self.post.smallest() {
            self.meter.resize(d, [t.width(), t.height()]);
        }
        self.targets = Some(targets);
    }

    /// Draws one frame into `target`, which has `size` pixels.
    pub fn render(
        &mut self,
        state: &FrameState,
        layers: &mut [&mut dyn Layer],
        target: &w::TextureView,
        size: [u32; 2],
    ) {
        let scaled = size.map(|v| ((v as f32 * self.core.settings.scale) as u32).max(16));
        if self.targets.as_ref().is_none_or(|t| t.size != scaled) {
            self.resize(scaled);
        }
        let aspect = size[0] as f32 / size[1] as f32;
        let light = Daylight::at(state.hour, &state.air, state.flash, &state.night);
        let camera = state.camera;
        let matrix = camera.matrix(aspect);
        let lit = light.sun_strength > 0.02 && !state.bores.deep();
        let placed = self
            .shadows
            .place(&camera, aspect, light.caster, self.number, lit);
        let view = View {
            clip_from_rel: matrix,
            planes: planes_of(&matrix),
            cascades: placed.planes,
            fresh: placed.fresh,
            pixel: 2. * (camera.fov.to_radians() * 0.5).tan() / scaled[1] as f32,
            size: scaled,
            focus: state.focus,
            time: state.time,
            dt: state.dt,
            night: light.night,
            light,
            air: state.air,
            camera,
        };
        self.lamps.clear();
        for layer in layers.iter_mut() {
            layer.prepare(&self.core, &view, &mut self.lamps);
        }
        let (corner, lit_lamps) = self.lights.sort(&mut self.lamps, camera.eye, state.focus);
        self.lights.upload(&self.core.queue);

        let speed = (0.004 + state.air.wind * 0.016) * state.dt;
        self.drift += glam::Vec2::new(speed, speed * 0.4);
        // The sky is drawn at once when it has jumped, and piece by piece while it only drifts.
        let jumped = self.last.is_none_or(|(sun, air)| {
            sun.distance(light.sun) > 0.05
                || (air.cloud - state.air.cloud).abs() > 0.08
                || (air.fog - state.air.fog).abs() > 0.1
        });
        if jumped {
            self.clouds.renew();
        }
        self.last = Some((light.sun, state.air));
        let (sky, share) = self.clouds.shown();
        self.night.prepare(&self.core.queue, state.hour, view.light.sun.y, &state.night, &Veils { haze: state.air.haze, time: state.time });
        self.upload(state, &view, &placed, corner, lit_lamps, share);

        let mut enc = self
            .core
            .device
            .create_command_encoder(&w::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let gpu = (&self.core.device, &self.core.queue);
        if let Some(t) = &mut self.timer {
            t.begin(gpu.0, self.number, &mut enc);
        }
        {
            let stamps = self
                .timer
                .as_mut()
                .and_then(|t| t.stamp(timer::CULL, true, true));
            let mut pass = enc.begin_compute_pass(&w::ComputePassDescriptor {
                label: Some("cull"),
                timestamp_writes: stamps.as_ref().map(|s| w::ComputePassTimestampWrites {
                    query_set: s.query_set,
                    beginning_of_pass_write_index: s.beginning_of_pass_write_index,
                    end_of_pass_write_index: s.end_of_pass_write_index,
                }),
            });
            for layer in layers.iter() {
                layer.compute(&mut pass);
            }
        }
        let first = placed.fresh.iter().position(|f| *f);
        let last = placed.fresh.iter().rposition(|f| *f);
        for c in (0..CASCADES).filter(|c| placed.fresh[*c]) {
            let stamps = self
                .timer
                .as_mut()
                .and_then(|t| t.stamp(timer::SHADOWS, Some(c) == first, Some(c) == last));
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &self.shadows.layers[c],
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(1.),
                        store: w::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamps,
                occlusion_query_set: None,
            });
            pass.set_bind_group(
                0,
                &self.shadow_group,
                &[(STRIDE * (1 + c as u64)) as u32],
            );
            for layer in layers.iter() {
                layer.cast(&mut pass, c);
            }
        }
        let stamps = self
            .timer
            .as_mut()
            .and_then(|t| t.stamp(timer::CLOUDS, true, true));
        self.clouds.draw(
            gpu.1,
            &mut enc,
            &self.groups,
            self.drift.to_array(),
            [state.air.cloud, ((-0.14 - view.light.sun.y) / 0.16).clamp(0., 1.)],
            stamps,
        );
        let targets = self.targets.as_ref().expect("resized above");
        {
            let stamps = self
                .timer
                .as_mut()
                .and_then(|t| t.stamp(timer::SCENE, true, true));
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &targets.colour,
                    resolve_target: Some(&targets.scene),
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::BLACK),
                        // The samples live in tile memory and are never written out.
                        store: w::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamps,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.groups[sky], &[]);
            for layer in layers.iter() {
                layer.draw(&mut pass);
            }
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(1, &self.night.group, &[]);
            pass.draw(0..3, 0..1);
            self.night.draw(&mut pass);
            for layer in layers.iter() {
                layer.blend(&mut pass);
            }
        }
        self.post.bloom(&mut enc, &mut self.timer);
        if let Some(t) = self.post.smallest() {
            let gain = if state.exposure > 0. { state.exposure } else { 1. };
            self.meter.copy(gpu.0, &mut enc, t, self.number, gain);
        }
        let stamps = self
            .timer
            .as_mut()
            .and_then(|t| t.stamp(timer::FINISH, true, true));
        self.post.develop(
            gpu.1,
            &mut enc,
            target,
            size,
            &self.core.settings.look,
            light.night * (1. - state.flash.min(1.)),
            (state.time % 64.) as f32 * 7.13,
            stamps,
        );
        gpu.1.submit([enc.finish()]);
        self.meter.submitted();
        if let Some(t) = &mut self.timer {
            t.submitted(gpu.1);
        }
        self.number += 1;
        self.view = Some(view);
    }

    fn upload(
        &self,
        state: &FrameState,
        view: &View,
        placed: &super::shadows::Placed,
        corner: [f32; 2],
        lamps: usize,
        share: f32,
    ) {
        let (light, air, eye) = (&view.light, &state.air, view.camera.eye);
        let wrap = |v: f64| v.rem_euclid(WRAP) as f32;
        let strong = light.sun_strength / std::f32::consts::PI;
        let ambient = if state.ambient > 0. { state.ambient } else { 1. };
        let shade = light.shade_strength / std::f32::consts::PI * ambient;
        // Where hills hide the sky one sees the hills: some of them in the sun, all of them under the sky.
        let around = light.sun_colour * Vec3::new(0.86, 1., 0.68) * strong * ambient * 0.13 + light.shade * shade * 0.24;
        // Haze per metre when something fills the air, where `least` metres are all that can be seen at the worst.
        let thick = |share: f32, least: f32| {
            if share <= 0. {
                0.
            } else {
                1. / (60_000. * (least / 60_000f32).powf(share)) - 1. / 60_000.
            }
        };
        let mist = 1. / 60_000.
            + thick(air.rain.powf(0.8), 520.)
            + thick(air.snow.powf(0.8), 105.)
            + thick(air.fog.powf(0.6), 36.)
            + thick(air.dust.powf(0.7), 80.);
        let bow = (air.rain * 6. + 0.25 * air.cloud).min(1.)
            * (1. - air.cloud * 0.92).max(0.)
            * (1. - air.fog)
            * (light.sun.y * 9.).clamp(0., 1.)
            * 1.9;
        // Maps are measured at the corners of their texels, and textures are read at the middle.
        let maps: [DVec2; 2] = std::array::from_fn(|i| {
            state.shade.middle[i] - DVec2::splat(state.shade.step[i] * 0.5) - DVec2::new(eye.x, eye.z)
        });
        let exposure = light.exposure * if state.exposure > 0. { state.exposure } else { 1. };
        let lamp = state.headlamps.unwrap_or(Headlamps {
            at: eye,
            toward: Vec3::Z,
            power: 0.,
            high: 0.,
        });
        let [width, height] = view.size.map(|v| v as f32);
        let frame = Frame {
            clip_from_rel: view.clip_from_rel,
            rel_from_clip: view.clip_from_rel.inverse(),
            cascades: placed.matrices,
            texels: Vec4::new(placed.texel[0], placed.texel[1], placed.texel[2], 0.),
            eye: Vec4::new(
                wrap(eye.x),
                eye.y as f32,
                wrap(eye.z),
                state.time.rem_euclid(WRAP) as f32,
            ),
            gaze: view.camera.forward.normalize().extend(view.pixel),
            caster: light
                .caster
                .extend(if light.sun_strength > 0.02 && !state.bores.deep() {
                    1.
                } else {
                    0.
                }),
            sun: light.sun.extend(light.night),
            sunlight: (light.sun_colour * strong).extend(exposure),
            above: (light.shade * shade).extend(state.flash),
            below: (light.bounce * shade).extend(f32::from(state.bores.inside.is_some())),
            top: light.top.extend(air.cloud),
            edge: light.edge.extend(bow),
            glow: light.glow.extend(air.wind),
            air: Vec4::new(
                0.00048 * air.haze,
                mist,
                share,
                self.core.settings.detail,
            ),
            deck: Vec4::new(air.deck, 54., air.veil * 0.006, air.rain),
            drift: Vec4::new(self.drift.x, self.drift.y, air.snow, air.dust),
            ground: Vec4::new(air.wet, air.fresh, air.freeze, air.melt),
            more: Vec4::new(air.ice, 0.000155 * air.haze, state.hour, 0.),
            shade_at: Vec4::new(
                maps[0].x as f32,
                maps[0].y as f32,
                maps[1].x as f32,
                maps[1].y as f32,
            ),
            shade_of: Vec4::new(
                (state.shade.step[0] * SHADE_SIDE as f64) as f32,
                (state.shade.step[1] * SHADE_SIDE as f64) as f32,
                state.shade.phase,
                0.,
            ),
            focus: view.rel(state.focus).extend(lamps as f32),
            lamp_at: view.rel(lamp.at).extend(lamp.power),
            lamp_to: lamp.toward.normalize_or(Vec3::Z).extend(lamp.high),
            grid: Vec4::new(corner[0], corner[1], CELL, GRID as f32),
            size: Vec4::new(width, height, 1. / width, 1. / height),
            around: around.extend(((0.02 - light.sun.y) / 0.12).clamp(0., 1.) * 0.15),
            bore_at: state.bores.at.map(|(at, half)| view.rel(at).extend(half)),
            bore_way: state.bores.way,
            bore_climb: state.bores.climb,
            bore_long: state.bores.long,
        };
        let mut bytes = [0u8; STRIDE as usize * (1 + CASCADES)];
        for copy in 0..=CASCADES {
            let mut f = frame;
            if copy > 0 {
                f.clip_from_rel = placed.matrices[copy - 1];
            }
            let at = copy * STRIDE as usize;
            bytes[at..at + std::mem::size_of::<Frame>()].copy_from_slice(bytemuck::bytes_of(&f));
        }
        self.core.queue.write_buffer(&self.frame, 0, &bytes);
    }
}
