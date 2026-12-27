//! People. They all share one body (`scenery::models::people`), which is drawn instanced in three finenesses. `pose` works
//! out how each of them holds itself, `dress` what they wear, and the shader moves the corners. It knows nothing of dhabas:
//! whoever wants people somewhere fills the list.
mod dress;
mod pose;

pub use dress::{Dress, Trade};
pub use pose::{Doing, Moves, Stance};
pub use scenery::models::people::Part;

use crate::core::{pool, Core, Kind, Lamps, Layer, Paint, Shape, View, CASCADES, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, DVec3, Vec3, Vec4};
use scenery::models::people::{bone, joint, person, Fineness};
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use wgpu as w;

const VIEWS: usize = CASCADES + 1;
/// More than anybody simulates at once.
pub const MOST_PEOPLE: usize = 96;
/// Metres up to which a face and fingers, and then clothes and things in the hand, can be made out.
const CLOSE: f32 = 9.;
const NEAR: f32 = 34.;
const SHADOWS: f32 = 55.;
/// Between these they fade away: a person is two pixels tall by then.
const FAINT: f32 = 200.;
const SEEN: f32 = 235.;
/// Seconds that it takes to change from one thing to another.
const EASE: f32 = 0.55;

/// Somebody, as whoever simulates them hands them over.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    pub here: bool,
    /// The ground, or floor, between their feet.
    pub at: DVec3,
    pub yaw: f32,
    pub trade: Trade,
    pub woman: bool,
    /// 1 is a grown person 1.7 m tall.
    pub size: f32,
    /// What is in the right hand.
    pub holds: Option<Part>,
    pub moves: Moves,
    /// Goes up when this becomes somebody else.
    pub jumps: u32,
}

/// What is remembered about somebody between two pictures.
#[derive(Clone, Copy)]
struct Body {
    jumps: Option<u32>,
    doing: Doing,
    from: Stance,
    now: Stance,
    blend: f32,
    step: f32,
    yaw: f32,
    there: f32,
    dress: Dress,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Row {
    place: [f32; 4],
    /// Size, how much of them is there, a number of their own, and whether it is a child.
    form: [f32; 4],
    parts: [u32; 4],
    dyes: [[f32; 4]; 5],
    bones: [[Vec4; 3]; bone::COUNT],
}

pub struct PeopleLayer {
    pub people: Vec<Person>,
    /// How many were drawn in the last picture.
    pub seen: usize,
    bodies: Vec<Option<Body>>,
    rows: Vec<Row>,
    which: Vec<u32>,
    draws: [Vec<(usize, Range<u32>)>; VIEWS],
    sorted: Vec<(usize, u32)>,
    shapes: Vec<Shape>,
    vertices: w::Buffer,
    indices: w::Buffer,
    buffer: w::Buffer,
    list: w::Buffer,
    group: w::BindGroup,
    solid: w::RenderPipeline,
    shadow: w::RenderPipeline,
    time: f32,
}

impl PeopleLayer {
    pub fn new(core: &Core) -> Self {
        let d = &core.device;
        let (vertices, indices, shapes) = pool(d, "people", &Fineness::ALL.map(person));
        let store = |label, size: usize| d.create_buffer(&w::BufferDescriptor { label: Some(label), size: size as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let buffer = store("people", MOST_PEOPLE * size_of::<Row>());
        let list = store("who", MOST_PEOPLE * VIEWS * 4);
        let entry = |binding, visibility| w::BindGroupLayoutEntry { binding, visibility, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor { label: Some("people"), entries: &[entry(0, w::ShaderStages::VERTEX_FRAGMENT), entry(1, w::ShaderStages::VERTEX)] });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("people"),
            layout: &layout,
            entries: &[w::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }, w::BindGroupEntry { binding: 1, resource: list.as_entire_binding() }],
        });
        let module = core.shader("people", &[include_str!("people.wgsl")]);
        let pipeline = |kind| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], cull: None, ..Paint::new("people", &module, kind) });
        Self {
            people: vec![],
            seen: 0,
            bodies: vec![],
            rows: Vec::with_capacity(MOST_PEOPLE),
            which: Vec::with_capacity(MOST_PEOPLE * VIEWS),
            draws: Default::default(),
            sorted: vec![],
            shapes,
            vertices,
            indices,
            buffer,
            list,
            group,
            solid: pipeline(Kind::Opaque),
            shadow: pipeline(Kind::Shadow),
            time: 0.,
        }
    }

    /// Moves everybody on, and writes a row for each who is near enough to be seen.
    fn live(&mut self, view: &View) {
        let dt = view.dt;
        // Wraps after half an hour, before sines lose their smoothness.
        self.time = (self.time + dt) % 1800.;
        self.rows.clear();
        self.bodies.resize(self.people.len(), None);
        for (p, kept) in self.people.iter().zip(&mut self.bodies) {
            let rel = view.rel(p.at);
            let far = rel.length();
            if !p.here || far > SEEN || self.rows.len() == MOST_PEOPLE {
                *kept = None;
                continue;
            }
            let mut m = Moves { time: self.time, ..p.moves };
            let b = kept.get_or_insert_with(|| {
                let still = Stance::of(&m);
                // Whoever comes into being far away fades in. The first picture shows everybody at once.
                Body { jumps: None, doing: m.doing, from: still, now: still, blend: 1., step: m.luck * TAU, yaw: p.yaw, there: 1., dress: Dress::of(p.trade, p.woman, m.luck) }
            });
            if b.jumps != Some(p.jumps) {
                let known = b.jumps.is_some();
                let still = Stance::of(&m);
                *b = Body { jumps: Some(p.jumps), doing: m.doing, from: still, now: still, blend: 1., step: m.luck * TAU, yaw: p.yaw, there: if known && far > 60. { 0. } else { 1. }, dress: Dress::of(p.trade, p.woman, m.luck) };
            }
            b.there = (b.there + dt * 1.2).min(1.);
            if b.doing != m.doing {
                (b.doing, b.from, b.blend) = (m.doing, b.now, 0.);
            }
            b.blend = (b.blend + dt / EASE).min(1.);
            // Feet do not slide: how fast legs swing follows from how far they reach.
            let pace = m.pace / p.size;
            b.step = (b.step + TAU * dt * pace * pose::STANCE / (2. * pose::step_of(pace))) % TAU;
            m.step = b.step;
            m.pace = pace;
            m.seat /= p.size;
            m.carries = p.holds.is_some_and(|h| matches!(h, Part::Glass | Part::Plate | Part::Kettle));
            b.yaw += ((p.yaw - b.yaw + PI).rem_euclid(TAU) - PI) * (1. - (-7. * dt).exp());
            let t = b.blend * b.blend * (3. - 2. * b.blend);
            let wanted = Stance::of(&m);
            let next = if t < 1. { b.from.mix(&wanted, t) } else { wanted };
            // The hands of a cook take a moment to get to the next job.
            let soft = if m.doing == Doing::Walk { 1. } else { 1. - (-13. * dt).exp() };
            b.now = if dt > 0. { b.now.mix(&next, soft) } else { next };
            let mut bones = b.now.bones();
            if p.size < 0.85 {
                // Children have larger heads for their size.
                let neck = Vec3::from(joint::NECK);
                bones[bone::HEAD as usize] = bones[bone::HEAD as usize] * Affine3A::from_translation(neck) * Affine3A::from_scale(Vec3::splat(1.2)) * Affine3A::from_translation(-neck);
            }
            let there = b.there * (1. - (far - FAINT) / (SEEN - FAINT)).clamp(0., 1.);
            let mut parts = b.dress.parts | Part::Body.bit();
            if let Some(h) = p.holds {
                parts |= h.bit();
            }
            self.rows.push(Row {
                place: rel.extend(b.yaw).to_array(),
                form: [p.size, there, m.luck, 0.],
                parts: [parts, 0, 0, 0],
                dyes: b.dress.dyes.map(|c| c.extend(0.).to_array()),
                bones: bones.map(|a| {
                    let m = a.matrix3;
                    [Vec4::new(m.x_axis.x, m.y_axis.x, m.z_axis.x, a.translation.x), Vec4::new(m.x_axis.y, m.y_axis.y, m.z_axis.y, a.translation.y), Vec4::new(m.x_axis.z, m.y_axis.z, m.z_axis.z, a.translation.z)]
                }),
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
        for (shape, who) in &self.draws[view] {
            let s = self.shapes[*shape];
            pass.draw_indexed(s.first..s.first + s.count, s.base, who.clone());
        }
    }
}

impl Layer for PeopleLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        self.live(view);
        self.which.clear();
        self.seen = 0;
        for v in 0..VIEWS {
            self.draws[v].clear();
            self.sorted.clear();
            if self.rows.is_empty() || v > 0 && !view.fresh[v - 1] {
                continue;
            }
            for (i, r) in self.rows.iter().enumerate() {
                let rel = Vec3::from_slice(&r.place);
                let far = rel.length();
                let at = view.camera.eye + rel.as_dvec3();
                let (lo, hi) = (at - DVec3::new(1., 0.3, 1.), at + DVec3::new(1., 2.1, 1.));
                if v == 0 && view.sees(lo, hi) {
                    self.sorted.push((if far < CLOSE { 0 } else if far < NEAR { 1 } else { 2 }, i as u32));
                } else if v > 0 && far < SHADOWS && view.casts(v - 1, lo, hi) {
                    self.sorted.push((if far < NEAR { 1 } else { 2 }, i as u32));
                }
            }
            if v == 0 {
                self.seen = self.sorted.len();
            }
            self.sorted.sort_unstable();
            for group in self.sorted.chunk_by(|a, b| a.0 == b.0) {
                let first = self.which.len() as u32;
                self.which.extend(group.iter().map(|s| s.1));
                self.draws[v].push((group[0].0, first..self.which.len() as u32));
            }
        }
        if !self.which.is_empty() {
            core.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.rows));
            core.queue.write_buffer(&self.list, 0, bytemuck::cast_slice(&self.which));
        }
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        self.paint(pass, cascade + 1);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.paint(pass, 0);
    }
}
