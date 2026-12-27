//! Whoever is on foot beside the road, and what falls onto it: animals, people, rocks and the small stones that run ahead of
//! them. Legs, necks and tails are moved by the shader, so that a walker is no more than twenty numbers.
mod rubble;

pub use rubble::{Rubble, Scree};

use crate::core::{pool, Core, Kind, Lamps, Layer, Paint, Shape, View, CASCADES, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Quat, Vec3};
use scenery::models::{Creatures, Detail, Limb, CREATURE_NAMES, LIMBS};
pub use scenery::Mesh;
use scenery::Vertex;
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use wgpu as w;

const VIEWS: usize = CASCADES + 1;
/// Creatures, rocks and small stones that fit, in all views together.
const MOST: usize = 1400;
/// Metres to where the simple models take over, where shadows end, and where nobody can be made out any more.
const SIMPLE: f32 = 24.;
const SHADOWS: f32 = 70.;
const SEEN: f32 = 340.;
/// Shapes from this number on are stones. The shader knows it too.
const STONES: usize = CREATURE_NAMES.len();
const MONKEY: usize = 6;
const MONKEY_SIT: usize = 7;

/// Height of the hip, reach of a step as a slope, and walking speed, in the order of `CREATURE_NAMES`. They decide how fast
/// the legs go.
const STEPS: [[f32; 3]; CREATURE_NAMES.len()] = [
    [0.4, 0.42, 0.85],
    [0.48, 0.42, 0.9],
    [0.84, 0.36, 0.8],
    [0.72, 0.36, 0.75],
    [0.86, 0.38, 1.1],
    [0.42, 0.5, 1.2],
    [0.38, 0.55, 1.],
    [0.38, 0.55, 1.],
    [0.86, 0.46, 1.3],
    [0.8, 0.46, 1.15],
    [0.8, 0.46, 0.95],
    [0.84, 0.46, 1.],
    [0.58, 0.5, 1.1],
];
/// Coats and clothes, the common ones more than once.
const COATS: [&[u32]; CREATURE_NAMES.len()] = [
    &[0xe4dac4, 0xdcd1b9, 0xe9e0cd, 0xd6cab0, 0xcfc2a6, 0x6d5139, 0x4b382a, 0xe0d5bf],
    &[0x241d19, 0x2e2520, 0x8a6240, 0xcdbfa6, 0x3a2f29, 0x6e4c33, 0xd8ccb6, 0x1f1a17],
    &[0xdcd3c3, 0xcfc4b0, 0x8f5e3a, 0x6f452b, 0x2a211d, 0xb99b78, 0xe2dacb, 0x9b6a42],
    &[0x1d1714, 0x261c17, 0x15110f, 0x33241b, 0x1a1513],
    &[0x4a3527, 0x5c4330, 0x35281f, 0x7a6552, 0x2b221c],
    &[0xa9814f, 0x8d6a42, 0x2c241f, 0xb99a6c, 0x6e4f35, 0xcfc0a4],
    &[0x9b8566, 0x8b775b, 0xa89474],
    &[0x9b8566, 0x8b775b, 0xa89474],
    &[0x4e5a68, 0x6d5a45, 0x39463f, 0x8c8a80, 0x5e3b33, 0xb8b2a0],
    &[0x9c2f4e, 0x1f6d73, 0xb8662a, 0x5b3a78, 0x2f7a4c, 0xb03a2e],
    &[0x86314a, 0x2b6470, 0xa4602f, 0x4d6b38, 0x7b3f73],
    &[0xffffff],
    &[0x9a2f2b, 0x27406e, 0x2e6b4f, 0x7a4a8c, 0xc06a28],
];

fn colour(hex: u32) -> Vec3 {
    Vec3::new((hex >> 16) as f32, (hex >> 8 & 255) as f32, (hex & 255) as f32).map(|v| (v / 255.).powf(2.2))
}

/// One animal or person.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub here: bool,
    /// Which of `scenery::models::CREATURE_NAMES`.
    pub kind: usize,
    pub at: DVec3,
    pub yaw: f32,
    /// 0 to 1, for its colours, and how large it is.
    pub look: f32,
    pub size: f32,
    /// How steeply the ground rises ahead of it, how far its head is down, and how fast it goes.
    pub slope: f32,
    pub graze: f32,
    pub pace: f32,
    /// Goes up whenever it is somebody else.
    pub jumps: u32,
}

/// One rock. Its shape is one of those that the layer was made with, in metres.
#[derive(Clone, Copy, Debug)]
pub struct Rock {
    pub shape: usize,
    pub at: DVec3,
    pub turn: Quat,
}

/// What is remembered of a walker between two pictures.
#[derive(Clone, Copy, Default)]
struct Gait {
    step: f32,
    stride: f32,
    hurry: f32,
    yaw: f32,
    jumps: Option<u32>,
    there: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Row {
    place: [f32; 4],
    beat: [f32; 4],
    coat: [f32; 4],
    form: [f32; 4],
    turn: [f32; 4],
}

/// Something to be drawn: near and far shape, how near the simple one takes over, and its size.
struct Thing {
    shapes: [usize; 2],
    simple: f32,
    reach: f64,
    shadow: bool,
    at: DVec3,
    row: Row,
}

pub struct LifeLayer {
    pub walkers: Vec<Walker>,
    pub rocks: Vec<Rock>,
    pub rubble: Rubble,
    /// How dry the country is, 0 to 1. It gives the rocks their colour.
    pub dry: f32,
    gaits: Vec<Gait>,
    things: Vec<Thing>,
    rows: Vec<Row>,
    draws: [Vec<(usize, Range<u32>)>; VIEWS],
    sorted: Vec<(usize, u32)>,
    seen: usize,
    shapes: Vec<Shape>,
    vertices: w::Buffer,
    indices: w::Buffer,
    buffer: w::Buffer,
    group: w::BindGroup,
    solid: w::RenderPipeline,
    shadow: w::RenderPipeline,
}

/// A lump of stone. `reach` says how far its surface is from its middle in each direction, in metres.
pub fn stone(detail: u32, reach: impl Fn([f32; 3]) -> f32) -> Mesh {
    let (points, faces) = scenery::flora::boulders::ball(detail);
    let mut mesh = Mesh::default();
    // Broken faces are flat, so that no corner is shared.
    for face in faces {
        let [a, b, c] = face.map(|i| {
            let p = points[i as usize];
            Vec3::from(p) * reach(p)
        });
        let n = (b - a).cross(c - a);
        let n = if n.dot(a + b + c) < 0. { -n } else { n };
        let first = mesh.vertices.len() as u32;
        mesh.vertices.extend([a, b, c].map(|p| Vertex::new(p.to_array(), n.normalize_or(Vec3::Y).to_array(), [0.; 2], [255; 4], 240)));
        mesh.indices.extend(if (b - a).cross(c - a).dot(n) > 0. { [first, first + 1, first + 2] } else { [first, first + 2, first + 1] });
    }
    mesh
}

impl LifeLayer {
    /// `rocks` are the shapes of the large ones, which physics knows as well.
    pub fn new(core: &Core, rocks: &[Mesh]) -> anyhow::Result<Self> {
        let d = &core.device;
        let creatures = Creatures::load()?;
        let mut limbs = vec![Limb::default(); STONES * LIMBS];
        let mut meshes: Vec<Mesh> = vec![];
        for (k, c) in creatures.all.into_iter().enumerate() {
            limbs[k * LIMBS..k * LIMBS + c.limbs.len()].copy_from_slice(&c.limbs);
            let Detail { high, low } = c.shape;
            meshes.extend([high, low]);
        }
        meshes.extend_from_slice(rocks);
        // Two kinds of chips, whose sides are all a little different.
        for k in 0..2u32 {
            meshes.push(stone(0, |[x, y, z]| 0.8 + 0.2 * (x * 5. + y * 3. + z * 7. + k as f32 * 2.).sin()));
        }
        let (vertices, indices, shapes) = pool(d, "life", &meshes);
        let store = |label, size: usize| d.create_buffer(&w::BufferDescriptor { label: Some(label), size: size as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let buffer = store("life", MOST * size_of::<Row>());
        let limb_buffer = store("limbs", limbs.len() * size_of::<Limb>());
        core.queue.write_buffer(&limb_buffer, 0, bytemuck::cast_slice(&limbs));
        let entry = |binding, visibility| w::BindGroupLayoutEntry { binding, visibility, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("life"), entries: &[entry(0, w::ShaderStages::VERTEX_FRAGMENT), entry(1, w::ShaderStages::VERTEX)] });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("life"),
            layout: &layout,
            entries: &[w::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }, w::BindGroupEntry { binding: 1, resource: limb_buffer.as_entire_binding() }],
        });
        let module = core.shader("life", &[include_str!("life.wgsl")]);
        let pipeline = |kind| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], cull: None, ..Paint::new("life", &module, kind) });
        Ok(Self {
            walkers: vec![],
            rocks: vec![],
            rubble: Rubble::default(),
            dry: 0.,
            gaits: vec![],
            things: vec![],
            rows: Vec::with_capacity(MOST),
            draws: Default::default(),
            sorted: vec![],
            seen: 0,
            shapes,
            vertices,
            indices,
            buffer,
            group,
            solid: pipeline(Kind::Opaque),
            shadow: pipeline(Kind::Shadow),
        })
    }

    /// Walkers that the last picture showed.
    pub fn seen(&self) -> usize {
        self.seen
    }

    /// Moves everybody's legs on by one picture. After a cut nobody fades in.
    fn walk(&mut self, view: &View) {
        let dt = view.dt;
        self.gaits.resize(self.walkers.len(), Gait::default());
        for (w, g) in self.walkers.iter().zip(&mut self.gaits) {
            if !w.here {
                *g = Gait::default();
                continue;
            }
            // Someone who sat gets up to go.
            let kind = if w.kind == MONKEY_SIT && w.pace > 0.25 { MONKEY } else { w.kind };
            let [hip, swing, walk] = STEPS[kind];
            if g.jumps != Some(w.jumps) {
                // Those who are far away when they come fade in, and those who are near were always there.
                let far = view.rel(w.at).length() > 120. && g.jumps.is_some();
                *g = Gait { step: w.look * 40., yaw: w.yaw, jumps: Some(w.jumps), there: f32::from(!far), ..Gait::default() };
            }
            g.there = (g.there + dt * 1.5).min(1.);
            // The feet stay where they were put down: a full step carries it four times the reach of a leg.
            let moving = if w.pace > 0.06 { (0.4 + 0.6 * w.pace / walk).min(1.) } else { 0. };
            g.stride += (moving - g.stride) * (1. - (-7. * dt).exp());
            let run = ((w.pace - walk * 1.5) / (walk * 1.5)).clamp(0., 1.);
            g.hurry += (run - g.hurry) * (1. - (-6. * dt).exp());
            let reach = g.stride * (1. + g.hurry * 0.55);
            if reach > 0.05 {
                g.step = (g.step + w.pace.min(7.) * dt * TAU / (4. * hip * w.size * swing * reach).max(0.12)) % TAU;
            }
            g.yaw += ((w.yaw - g.yaw + PI).rem_euclid(TAU) - PI) * (1. - (-14. * dt).exp());
            let list = COATS[w.kind];
            let coat = colour(list[(w.look * 997.) as usize % list.len()]);
            // Half of the darker goats, cows and dogs have white patches.
            let patched = matches!(w.kind, 1 | 2 | 5) && coat.x < 0.4 && (w.look * 61.).fract() < 0.5;
            let head = w.graze * w.graze * (3. - 2. * w.graze);
            let rel = view.rel(w.at);
            self.things.push(Thing {
                shapes: [kind * 2, kind * 2 + 1],
                simple: SIMPLE * if w.size > 0.8 { 1. } else { 0.8 },
                reach: 2.2,
                shadow: true,
                at: w.at,
                row: Row {
                    place: rel.extend(g.yaw).to_array(),
                    beat: [g.step, reach, head, g.hurry],
                    coat: coat.extend(f32::from(patched)).to_array(),
                    form: [w.size, w.slope, w.look, kind as f32],
                    turn: [0., 0., 0., if g.there < 1. { -1. - g.there } else { 1. }],
                },
            });
        }
    }

    fn lie(&mut self, view: &View) {
        let first = STONES * 2;
        let chips = self.shapes.len() - 2;
        // Grey in the wet hills, and brown in the high desert.
        let stone = Vec3::new(0.36, 0.34, 0.31).lerp(Vec3::new(0.46, 0.36, 0.26), self.dry);
        for r in &self.rocks {
            let luck = (r.shape as f32 * 0.377).fract();
            // The sign of the last number is taken, and a turn may have either.
            let q = if r.turn.w < 0. { -r.turn } else { r.turn };
            self.things.push(Thing {
                shapes: [first + r.shape; 2],
                simple: f32::MAX,
                reach: 0.8,
                shadow: true,
                at: r.at,
                row: Row { place: view.rel(r.at).extend(0.).to_array(), beat: [0.; 4], coat: (stone * (0.85 + 0.3 * luck)).extend(0.).to_array(), form: [1., 1., luck, STONES as f32], turn: q.to_array() },
            });
        }
        for (k, s) in self.rubble.stones().iter().enumerate() {
            let luck = (k as f32 * 0.618).fract();
            // They turn over as they go.
            let turn = Quat::from_axis_angle(Vec3::new(luck, 0.3, 1. - luck).normalize(), (s.gone * 4. + luck * 6.) % PI);
            self.things.push(Thing {
                shapes: [chips + k % 2; 2],
                simple: f32::MAX,
                reach: 0.2,
                shadow: false,
                at: s.at,
                row: Row { place: view.rel(s.at).extend(0.).to_array(), beat: [0.; 4], coat: (stone * (0.6 + 0.5 * luck)).extend(0.).to_array(), form: [s.size, 0.5 + 0.4 * luck, luck, STONES as f32], turn: turn.to_array() },
            });
        }
    }

    fn paint(&self, pass: &mut w::RenderPass, view: usize) {
        if self.draws[view].is_empty() {
            return;
        }
        pass.set_pipeline(if view > 0 { &self.shadow } else { &self.solid });
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        for (shape, rows) in &self.draws[view] {
            let s = self.shapes[*shape];
            pass.draw_indexed(s.first..s.first + s.count, s.base, rows.clone());
        }
    }
}

impl Layer for LifeLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        self.things.clear();
        self.walk(view);
        let walkers = self.things.len();
        self.lie(view);
        self.rows.clear();
        for v in 0..VIEWS {
            self.draws[v].clear();
            self.sorted.clear();
            if v > 0 && !view.fresh[v - 1] {
                continue;
            }
            for (i, t) in self.things.iter().enumerate() {
                let far = Vec3::from_slice(&t.row.place).length();
                let (lo, hi) = (t.at - DVec3::splat(t.reach), t.at + DVec3::splat(t.reach));
                let seen = if v == 0 { far < SEEN && view.sees(lo, hi) } else { t.shadow && far < SHADOWS && view.casts(v - 1, lo, hi) };
                if seen {
                    self.sorted.push((t.shapes[usize::from(v > 0 || far > t.simple)], i as u32));
                }
            }
            if v == 0 {
                self.seen = self.sorted.iter().filter(|s| (s.1 as usize) < walkers).count();
            }
            self.sorted.truncate(MOST - self.rows.len());
            self.sorted.sort_unstable();
            for group in self.sorted.chunk_by(|a, b| a.0 == b.0) {
                let first = self.rows.len() as u32;
                self.rows.extend(group.iter().map(|(_, i)| self.things[*i as usize].row));
                self.draws[v].push((group[0].0, first..self.rows.len() as u32));
            }
        }
        core.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.rows));
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        self.paint(pass, cascade + 1);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.paint(pass, 0);
    }
}
