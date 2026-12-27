//! Tunnels: the stone around their mouths, and the road and the lining behind it.
//!
//! The ground is a map of heights and closes over every tunnel. Its patches around the nearest mouths are drawn with a hole
//! in them, which [`BoreLayer::around`] describes. The same description tells all shaders what lies in the dark.
use crate::core::{Bores, Core, Kind, Lamps, Layer, Paint, View, CASCADES, VERTEX};
use glam::{DVec3, Vec4};
pub use scenery::tunnels::{tunnels, Mouth, Tunnel};
use std::ops::Range;
use wgpu as w;
use world::Land;

/// Metres at which tunnels are drawn at all, and at which the ground is cut open for them.
const SEEN: f64 = 2600.;
const OPEN: f64 = 1500.;
const VIEWS: usize = CASCADES + 1;
const STRIDE: u64 = 256;

struct Bore {
    corner: DVec3,
    lo: DVec3,
    hi: DVec3,
    mouths: [Mouth; 2],
    line: Vec<[f64; 3]>,
    indices: Range<u32>,
    base: i32,
    /// Views that it is seen in.
    views: u32,
}

pub struct BoreLayer {
    bores: Vec<Bore>,
    vertices: w::Buffer,
    indices: w::Buffer,
    places: w::Buffer,
    group: w::BindGroup,
    solid: w::RenderPipeline,
    shadow: w::RenderPipeline,
}

fn at(m: &Mouth) -> DVec3 {
    DVec3::new(m.x, m.y, m.z)
}

impl Bore {
    /// Metres from a place in the tunnel to the nearer of its ends, and nothing for a place outside.
    fn inside(&self, p: DVec3) -> Option<f64> {
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return None;
        }
        let deep = self.mouths.iter().map(|m| -((p.x - m.x) * m.hx + (p.z - m.z) * m.hz)).fold(f64::INFINITY, f64::min);
        let half = self.mouths[0].half;
        let near = self.line.iter().any(|q| (q[0] - p.x).hypot(q[2] - p.z) < half + 1. && (-1. ..8.).contains(&(p.y - q[1])));
        (deep > 0. && near).then_some(deep)
    }
}

impl BoreLayer {
    pub fn new(core: &Core, land: &Land) -> Self {
        let d = &core.device;
        let (mut vertices, mut indices, mut bores) = (vec![], vec![], vec![]);
        for Tunnel { origin, mesh, mouths, line } in tunnels(land) {
            let corner = DVec3::from(origin);
            let (lo, hi) = mesh.bounds();
            let first = indices.len() as u32;
            let base = vertices.len() as i32;
            vertices.extend(mesh.vertices);
            indices.extend(mesh.indices);
            bores.push(Bore { corner, lo: corner + DVec3::from(lo.map(f64::from)), hi: corner + DVec3::from(hi.map(f64::from)), mouths, line, indices: first..indices.len() as u32, base, views: 0 });
        }
        use w::util::DeviceExt;
        let buffer = |contents: &[u8], usage| d.create_buffer_init(&w::util::BufferInitDescriptor { label: Some("bores"), contents, usage });
        let places = d.create_buffer(&w::BufferDescriptor { label: Some("bores"), size: STRIDE * bores.len().max(1) as u64, usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let size = std::num::NonZeroU64::new(16);
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("bores"),
            entries: &[w::BindGroupLayoutEntry { binding: 0, visibility: w::ShaderStages::VERTEX, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: size }, count: None }],
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("bores"),
            layout: &layout,
            entries: &[w::BindGroupEntry { binding: 0, resource: w::BindingResource::Buffer(w::BufferBinding { buffer: &places, offset: 0, size }) }],
        });
        let shader = core.shader("bores", &[include_str!("../ground/road.wgsl"), include_str!("bores.wgsl")]);
        let make = |kind, fragment, cull| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], fragment, cull, ..Paint::new("bores", &shader, kind) });
        Self {
            vertices: buffer(bytemuck::cast_slice(&vertices), w::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&indices), w::BufferUsages::INDEX),
            solid: make(Kind::Opaque, Some("fragment"), Some(w::Face::Back)),
            // The sun must not find its way in from any side.
            shadow: make(Kind::Shadow, None, None),
            bores,
            places,
            group,
        }
    }

    /// The mouths around the eye, nearest first, but for the two ends of a tunnel that it is in.
    pub fn around(&self, eye: DVec3) -> Bores {
        let mut out = Bores::default();
        let within = self.bores.iter().enumerate().find_map(|(k, b)| b.inside(eye).map(|d| (k, d)));
        out.inside = within.map(|w| w.1 as f32);
        let mut near: Vec<(f64, &Mouth)> = self
            .bores
            .iter()
            .enumerate()
            .flat_map(|(k, b)| b.mouths.iter().map(move |m| (if within.is_some_and(|w| w.0 == k) { 0. } else { at(m).distance(eye) }, m)))
            .filter(|m| m.0 < OPEN)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, (_, m)) in near.into_iter().take(4).enumerate() {
            out.at[k] = (at(m), m.half as f32);
            out.way[k] = Vec4::new(m.hx as f32, m.hz as f32, m.behind as f32, m.curve as f32);
            out.climb[k] = m.climb as f32;
            out.long[k] = m.long as f32;
        }
        out
    }

    /// Boxes around the ground that these mouths cut away.
    pub fn gaps(&self, bores: &Bores, out: &mut Vec<[DVec3; 2]>) {
        out.clear();
        for (&(at, half), way) in bores.at.iter().zip(&bores.way).filter(|b| b.0 .1 > 0.) {
            let out_ = DVec3::new(way.x.into(), 0., way.y.into());
            let (a, b) = (at + out_ * 7., at - out_ * f64::from(way.z));
            let side = f64::from(half) + 2. + f64::from(way.w.abs() * way.z * way.z);
            let room = DVec3::new(side, 12., side);
            out.push([a.min(b) - room, a.max(b) + room]);
        }
    }

    fn paint(&self, pass: &mut w::RenderPass, pipeline: &w::RenderPipeline, view: usize) {
        if self.bores.iter().all(|b| b.views >> view & 1 == 0) {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        for (k, b) in self.bores.iter().enumerate().filter(|(_, b)| b.views >> view & 1 == 1) {
            pass.set_bind_group(1, &self.group, &[k as u32 * STRIDE as u32]);
            pass.draw_indexed(b.indices.clone(), b.base, 0..1);
        }
    }
}

impl Layer for BoreLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        for (k, b) in self.bores.iter_mut().enumerate() {
            let near = b.mouths.iter().any(|m| at(m).distance(view.camera.eye) < SEEN);
            b.views = 0;
            if !near {
                continue;
            }
            b.views = u32::from(view.sees(b.lo, b.hi));
            for c in 0..CASCADES {
                b.views |= u32::from(view.fresh[c] && view.casts(c, b.lo, b.hi)) << (c + 1);
            }
            if b.views != 0 {
                core.queue.write_buffer(&self.places, k as u64 * STRIDE, bytemuck::bytes_of(&view.rel(b.corner).extend(0.)));
            }
        }
        const { assert!(VIEWS <= 32) };
    }

    fn cast(&self, pass: &mut w::RenderPass, cascade: usize) {
        self.paint(pass, &self.shadow, cascade + 1);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.paint(pass, &self.solid, 0);
    }
}
