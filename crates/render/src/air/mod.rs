//! Whatever fills the air around the camera. The card moves everything by itself; the processor only says how hard it
//! falls, and keeps the list of puffs.
mod dice;
mod lightning;
mod spray;

pub use dice::Dice;
pub use lightning::{Lightning, Stroke};
pub use spray::{SprayWheel, WheelSpray};

use crate::core::{Core, Kind, Lamps, Layer, Paint, View};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, Vec4};
use wgpu as w;

const PUFFS: usize = 1400;
const SPLASHES: usize = 520;
/// Seconds that a splash lasts, and metres around the camera within which they can be seen.
const SPLASH_LIFE: f32 = 0.15;
const SPLASH_REACH: f32 = 17.;

/// A bit of dust, mud or water in the world.
#[derive(Clone, Copy, Debug)]
pub struct Puff {
    pub at: DVec3,
    pub velocity: Vec3,
    pub life: f32,
    pub size: f32,
    pub gravity: f32,
    pub opacity: f32,
    pub colour: Vec3,
}

struct Shower {
    count: u32,
    /// Fastest fall in m/s, and how far wind carries it along at full strength.
    fall: f32,
    carried: f32,
    wide: f32,
    /// Seconds that an eye blurs its movement over.
    blur: f32,
    wander: f32,
    far: f32,
    colour: [f32; 3],
    opacity: f32,
}
const SHOWERS: [Shower; 3] = [
    // Rain.
    Shower {
        count: 15000,
        fall: 9.2,
        carried: 5.5,
        wide: 0.0078,
        blur: 0.042,
        wander: 0.,
        far: 15.5,
        colour: [0.86, 0.92, 1.],
        opacity: 0.5,
    },
    // Snow.
    Shower {
        count: 16000,
        fall: 1.5,
        carried: 9.,
        wide: 0.021,
        blur: 0.014,
        wander: 0.34,
        far: 15.5,
        colour: [1., 1., 1.],
        opacity: 0.92,
    },
    // Grit, straw and scraps that a dust storm carries over the road.
    Shower {
        count: 2200,
        fall: 0.35,
        carried: 19.,
        wide: 0.013,
        blur: 0.02,
        wander: 0.5,
        far: 15.,
        colour: [0.42, 0.29, 0.16],
        opacity: 0.6,
    },
];

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Setup {
    showers: [[Vec4; 4]; 3],
    right: Vec4,
    up: Vec4,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PackedPuff {
    at: [f32; 3],
    age: f32,
    velocity: [f32; 3],
    size: f32,
    colour: [f32; 3],
    opacity: f32,
    gravity: f32,
    life: f32,
    luck: f32,
    wet: f32,
}

pub struct AirLayer {
    puffs: Vec<(Puff, f64, f32)>,
    splashes: Vec<(DVec3, f64)>,
    next_splash: usize,
    owed: f32,
    gone: [Vec3; 3],
    strength: [f32; 3],
    velocity: Vec3,
    last: Option<DVec3>,
    gust: f32,
    pub lightning: Lightning,
    /// 0 under a roof, where nothing falls.
    pub open: f32,
    pub dice: Dice,
    now: f64,
    // For the card.
    packed: Vec<PackedPuff>,
    order: Vec<(f32, u32)>,
    drops: Vec<[f32; 4]>,
    pieces: Vec<[f32; 8]>,
    setup: w::Buffer,
    buffers: [w::Buffer; 3],
    group: w::BindGroup,
    fall: w::RenderPipeline,
    puff: w::RenderPipeline,
    splash: w::RenderPipeline,
    bolt: w::RenderPipeline,
}

impl AirLayer {
    pub fn new(core: &Core) -> Self {
        let d = &core.device;
        let buffer = |label, size: usize, usage| {
            d.create_buffer(&w::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let storage = w::BufferUsages::STORAGE;
        let setup = buffer(
            "air",
            std::mem::size_of::<Setup>(),
            w::BufferUsages::UNIFORM,
        );
        let buffers = [
            buffer("puffs", PUFFS * std::mem::size_of::<PackedPuff>(), storage),
            buffer("splashes", SPLASHES * 16, storage),
            buffer("bolt", lightning::PIECES * 32, storage),
        ];
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("air"),
            entries: &std::array::from_fn::<_, 4, _>(|i| w::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: w::ShaderStages::VERTEX,
                ty: w::BindingType::Buffer {
                    ty: if i == 0 {
                        w::BufferBindingType::Uniform
                    } else {
                        w::BufferBindingType::Storage { read_only: true }
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("air"),
            layout: &layout,
            entries: &std::array::from_fn::<_, 4, _>(|i| w::BindGroupEntry {
                binding: i as u32,
                resource: if i == 0 {
                    setup.as_entire_binding()
                } else {
                    buffers[i - 1].as_entire_binding()
                },
            }),
        });
        let module = core.shader("air", &[include_str!("air.wgsl")]);
        let make = |vertex, fragment, kind| {
            core.pipeline(&Paint {
                vertex,
                fragment: Some(fragment),
                groups: &[&layout],
                cull: None,
                ..Paint::new(vertex, &module, kind)
            })
        };
        Self {
            fall: make("fall_vertex", "fall_fragment", Kind::Blend),
            puff: make("puff_vertex", "puff_fragment", Kind::Blend),
            splash: make("splash_vertex", "splash_fragment", Kind::Blend),
            bolt: make("bolt_vertex", "bolt_fragment", Kind::Add),
            setup,
            buffers,
            group,
            puffs: Vec::with_capacity(PUFFS),
            splashes: Vec::with_capacity(SPLASHES),
            next_splash: 0,
            owed: 0.,
            gone: [Vec3::ZERO; 3],
            strength: [0.; 3],
            velocity: Vec3::ZERO,
            last: None,
            gust: 0.,
            lightning: Lightning::default(),
            open: 1.,
            dice: Dice::new(0x2f_91a7),
            now: 0.,
            packed: Vec::with_capacity(PUFFS),
            order: Vec::with_capacity(PUFFS),
            drops: Vec::with_capacity(SPLASHES),
            pieces: Vec::with_capacity(lightning::PIECES),
        }
    }

    pub fn emit(&mut self, puff: Puff) {
        let luck = self.dice.next();
        if self.puffs.len() == PUFFS {
            // The oldest makes room.
            self.puffs.remove(0);
        }
        self.puffs.push((puff, self.now, luck));
    }

    /// What the wheels of one truck throw up. Returns how much dust was raised.
    pub fn spray(
        &mut self,
        from: &mut WheelSpray,
        wheels: &[SprayWheel],
        velocity: Vec3,
        dt: f32,
    ) -> f32 {
        let mut dice = self.dice.clone();
        let raised = from.update(wheels, velocity, dt, &mut dice, |p| self.emit(p));
        self.dice = dice;
        raised
    }

    /// Lets raindrops hit the ground in front of the camera. `height` finds the ground at a place in the world.
    pub fn splash(
        &mut self,
        rain: f32,
        eye: DVec3,
        forward: Vec3,
        height: impl Fn(f64, f64) -> f64,
        dt: f32,
    ) {
        let rain = rain * self.open;
        if rain <= 0.02 {
            return;
        }
        self.owed = (self.owed + dt * rain * (SPLASHES as f32 / SPLASH_LIFE) * 0.95)
            .min(SPLASHES as f32 / 3.);
        let ahead = Vec3::new(forward.x, 0., forward.z).normalize_or(Vec3::Z);
        while self.owed >= 1. {
            self.owed -= 1.;
            // Closer together near by, where they are seen best.
            let far = 1.5 + SPLASH_REACH * self.dice.next().powf(0.8);
            let (s, c) = (self.dice.even() * 2.2).sin_cos();
            let x = eye.x + ((ahead.x * c + ahead.z * s) * far) as f64;
            let z = eye.z + ((ahead.z * c - ahead.x * s) * far) as f64;
            let born = self.now - (self.dice.next() * dt) as f64;
            let drop = (DVec3::new(x, height(x, z) + 0.01, z), born);
            if self.splashes.len() < SPLASHES {
                self.splashes.push(drop);
            } else {
                self.splashes[self.next_splash] = drop;
            }
            self.next_splash = (self.next_splash + 1) % SPLASHES;
        }
    }

    pub fn alive(&self) -> usize {
        self.puffs.len()
    }
}

impl Layer for AirLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        let (dt, air, eye) = (view.dt, &view.air, view.camera.eye);
        self.now = view.time;
        if let (Some(last), true) = (self.last, dt > 0.) {
            let step = (eye - last).as_vec3() / dt;
            // Cuts are not movement.
            if step.length() < 90. {
                self.velocity = self.velocity.lerp(step, 1. - (-14. * dt).exp());
            }
        }
        self.last = Some(eye);
        self.gust += dt;
        let swell = 0.75 + 0.25 * (self.gust * 0.9).sin() * (self.gust * 0.37 + 1.).sin();
        let wind = air.wind * swell;
        self.strength = [
            (air.rain * 1.15).min(1.) * self.open,
            (air.snow * 1.15).min(1.) * self.open,
            air.dust * self.open,
        ];
        let right = view.camera.forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(view.camera.forward.normalize());
        let mut setup = Setup {
            right: right.extend(0.),
            up: up.extend(0.),
            ..Default::default()
        };
        for (i, kind) in SHOWERS.iter().enumerate() {
            let drift = Vec3::new(
                wind * 0.93 * kind.carried,
                -kind.fall,
                -wind * 0.37 * kind.carried,
            );
            self.gone[i] += drift * dt;
            if self.gone[i].y.abs() > 60_000. {
                self.gone[i] = Vec3::ZERO;
            }
            setup.showers[i] = [
                self.gone[i].extend(self.strength[i]),
                (drift - self.velocity).extend(kind.blur),
                Vec4::new(kind.wide, kind.wander, kind.far, kind.opacity),
                Vec3::from(kind.colour).extend(if kind.fall > 5. { 1. } else { 0. }),
            ];
        }
        let q = &core.queue;
        q.write_buffer(&self.setup, 0, bytemuck::bytes_of(&setup));

        let now = self.now;
        // Nothing may be older than its life, or younger than now after the clock was set back.
        let lives = |born: f64, life: f32| (0. ..life as f64).contains(&(now - born));
        self.puffs.retain(|(p, born, _)| lives(*born, p.life));
        self.order.clear();
        for (i, (p, born, _)) in self.puffs.iter().enumerate() {
            let at = view.rel(p.at) + p.velocity * (now - born) as f32 * 0.5;
            self.order.push((at.length_squared(), i as u32));
        }
        // Far ones first, so that near ones cover them.
        self.order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        self.packed.clear();
        self.packed.extend(self.order.iter().map(|(_, i)| {
            let (p, born, luck) = &self.puffs[*i as usize];
            PackedPuff {
                at: view.rel(p.at).to_array(),
                age: (now - born) as f32,
                velocity: p.velocity.to_array(),
                size: p.size,
                colour: p.colour.to_array(),
                opacity: p.opacity,
                gravity: p.gravity,
                life: p.life,
                luck: *luck,
                wet: if p.gravity > 1. { 1. } else { 0. },
            }
        }));
        self.drops.clear();
        self.drops.extend(
            self.splashes
                .iter()
                .filter(|s| lives(s.1, SPLASH_LIFE))
                .map(|s| {
                    view.rel(s.0)
                        .extend((now - s.1) as f32 / SPLASH_LIFE)
                        .to_array()
                }),
        );
        self.pieces.clear();
        if self.lightning.glow > 0. {
            self.pieces
                .extend(self.lightning.pieces.iter().map(|(a, b, wide)| {
                    let (a, b) = (view.rel(*a), view.rel(*b));
                    [a.x, a.y, a.z, *wide, b.x, b.y, b.z, self.lightning.glow]
                }));
        }
        for (buffer, bytes) in self.buffers.iter().zip([
            bytemuck::cast_slice::<_, u8>(&self.packed),
            bytemuck::cast_slice(&self.drops),
            bytemuck::cast_slice(&self.pieces),
        ]) {
            if !bytes.is_empty() {
                q.write_buffer(buffer, 0, bytes);
            }
        }
    }

    fn blend(&self, pass: &mut w::RenderPass) {
        pass.set_bind_group(1, &self.group, &[]);
        let mut draw = |pipeline, instances: std::ops::Range<u32>| {
            if !instances.is_empty() {
                pass.set_pipeline(pipeline);
                pass.draw(0..6, instances);
            }
        };
        draw(&self.bolt, 0..self.pieces.len() as u32);
        draw(&self.puff, 0..self.packed.len() as u32);
        draw(&self.splash, 0..self.drops.len() as u32);
        for (i, kind) in SHOWERS.iter().enumerate() {
            if self.strength[i] > 0.01 {
                let count = (kind.count as f32 * (self.strength[i] + 0.14).min(1.)).ceil() as u32;
                // The upper half of the number tells the shader which shower it is.
                let first = (i as u32) << 16;
                draw(&self.fall, first..first + count);
            }
        }
    }
}
