//! Birds in the air, on wires and in the fields. What they do is decided elsewhere: this only draws them, all with the same
//! two pipelines, and lets the shader move wings, heads and legs.
use crate::core::{pool, Core, Kind, Lamps, Layer, Paint, Shape, View, CASCADES, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Quat, Vec3};
use scenery::models::{bird_meshes, BirdLook, BIRDS, BIRD_LOOKS};
use std::ops::Range;
use wgpu as w;

/// The most of them at once.
pub const MOST: usize = 256;
/// The picture, and the shadow maps.
const VIEWS: usize = CASCADES + 1;
/// Pixels from wing tip to wing tip above which every feather is drawn.
const FINE: f32 = 26.;
/// Pixels below which there is nothing to see, and those over which one grows out of nothing.
const SPECK: f32 = 1.1;
/// Radians that a pixel of a shadow map is worth: shadows of small birds far away are lost on it anyway.
const SHADOWS: f32 = 90.;

/// How each kind looks, by its number.
pub fn looks() -> &'static [BirdLook] {
    &BIRD_LOOKS
}

/// One bird. +Z is its beak, and `at` its feet while it stands, or its middle in the air.
#[derive(Clone, Copy, Debug)]
pub struct Bird {
    /// Which of `scenery::BIRD_LOOKS`.
    pub look: usize,
    pub at: DVec3,
    pub turn: Quat,
    /// Wing beats in radians, how strong they are, and how far the wings are open.
    pub beat: f32,
    pub effort: f32,
    pub spread: f32,
    pub peck: f32,
    pub stands: f32,
    /// How much it brakes with wings and tail.
    pub flare: f32,
    pub there: f32,
    pub luck: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Row {
    place: [[f32; 4]; 3],
    wings: [f32; 4],
    pose: [f32; 4],
    looks: [f32; 4],
}

pub struct BirdLayer {
    pub birds: Vec<Bird>,
    rows: Vec<Row>,
    /// Shape and which rows, for each view.
    draws: [Vec<(usize, Range<u32>)>; VIEWS],
    sorted: Vec<(usize, u32)>,
    shapes: Vec<Shape>,
    vertices: w::Buffer,
    indices: w::Buffer,
    buffer: w::Buffer,
    group: w::BindGroup,
    solid: w::RenderPipeline,
    shadow: w::RenderPipeline,
}

impl BirdLayer {
    pub fn new(core: &Core) -> Self {
        let d = &core.device;
        let meshes: Vec<_> = (0..BIRDS).flat_map(bird_meshes).collect();
        let (vertices, indices, shapes) = pool(d, "birds", &meshes);
        let buffer = d.create_buffer(&w::BufferDescriptor { label: Some("birds"), size: (MOST * VIEWS * size_of::<Row>()) as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("birds"),
            entries: &[w::BindGroupLayoutEntry { binding: 0, visibility: w::ShaderStages::VERTEX_FRAGMENT, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor { label: Some("birds"), layout: &layout, entries: &[w::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
        let module = core.shader("birds", &[include_str!("birds.wgsl")]);
        let pipeline = |kind| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], cull: None, ..Paint::new("birds", &module, kind) });
        Self { birds: Vec::with_capacity(MOST), rows: Vec::with_capacity(MOST * VIEWS), draws: Default::default(), sorted: Vec::with_capacity(MOST), shapes, vertices, indices, buffer, group, solid: pipeline(Kind::Opaque), shadow: pipeline(Kind::Shadow) }
    }

    /// Birds that the last picture showed.
    pub fn seen(&self) -> usize {
        self.draws[0].iter().map(|d| d.1.len()).sum()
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

fn row(b: &Bird, rel: Vec3, size: f32) -> Row {
    let look = &BIRD_LOOKS[b.look];
    // No two are quite the same size and shade.
    let half = look.span / 2. * (0.94 + 0.12 * b.luck) * size;
    let m = Mat3::from_quat(b.turn) * half;
    let rel = rel + Vec3::Y * look.height() * b.stands * size;
    let tilt = look.stance * b.stands * (1. - b.spread * 0.6) - b.peck * (look.stance + if look.neck { 1. } else { 0.5 });
    let odd = (b.luck * 61.).fract();
    let shade = if b.look == 1 && odd > 0.9 { 1.7 } else { 0.86 + 0.28 * odd };
    Row {
        place: [m.row(0).extend(rel.x).to_array(), m.row(1).extend(rel.y).to_array(), m.row(2).extend(rel.z).to_array()],
        wings: [b.beat % std::f32::consts::TAU, b.effort, b.spread, look.raised],
        pose: [b.stands, b.peck, tilt, b.flare],
        looks: [shade, f32::from(look.neck), look.under, 0.],
    }
}

impl Layer for BirdLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        self.rows.clear();
        for v in 0..VIEWS {
            self.draws[v].clear();
            self.sorted.clear();
            if v > 0 && !view.fresh[v - 1] {
                continue;
            }
            for (i, b) in self.birds.iter().take(MOST).enumerate() {
                let span = BIRD_LOOKS[b.look].span;
                let far = view.rel(b.at).length().max(0.1);
                let wide = span / far / view.pixel;
                let reach = DVec3::splat(f64::from(span) * 0.7);
                let seen = if v == 0 { wide > SPECK && view.sees(b.at - reach, b.at + reach) } else { far < SHADOWS * span.max(0.6) && view.casts(v - 1, b.at - reach, b.at + reach) };
                if seen && b.there > 0. {
                    self.sorted.push((b.look * 2 + usize::from(v > 0 || wide < FINE), i as u32));
                }
            }
            self.sorted.sort_unstable();
            for group in self.sorted.chunk_by(|a, b| a.0 == b.0) {
                let first = self.rows.len() as u32;
                for (_, i) in group {
                    let b = &self.birds[*i as usize];
                    let rel = view.rel(b.at);
                    let wide = BIRD_LOOKS[b.look].span / rel.length().max(0.1) / view.pixel;
                    let size = if v == 0 { ((wide - SPECK) / SPECK).min(1.) } else { 1. } * b.there;
                    self.rows.push(row(b, rel, size));
                }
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
