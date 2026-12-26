//! Vehicles beyond the ones that are simulated. By night their lamps wander along the mountain roads. Where each one is
//! follows from the time alone, so nothing has to be kept.
use crate::core::{Core, Kind, Lamps, Layer, Paint, View};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use std::sync::Arc;
use wgpu as w;
use world::{Built, Land, ROAD_STEP};

/// Metres of road for one vehicle in the early evening.
const APART: f64 = 330.;
/// Simulated traffic has its own lamps up to about here.
const NEAR: f32 = 620.;
const FAR: f32 = 9_000.;
const MOST: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Point {
    at: [f32; 3],
    light: f32,
    tone: [f32; 4],
}

pub struct DistantLayer {
    land: Arc<Land>,
    /// Of the clock. Fewer drive late at night.
    pub hour: f32,
    points: Vec<Point>,
    buffer: w::Buffer,
    group: w::BindGroup,
    pipeline: w::RenderPipeline,
}

/// The share of vehicles that are still on the road.
fn awake(hour: f32) -> f64 {
    let late = f64::from((hour + 12.).rem_euclid(24.) - 12.);
    // From nine in the evening until two at night they go home, and from four on others set off.
    let evening = 1. - ((late + 3.) / 5.).clamp(0., 1.) * 0.85;
    let morning = 0.15 + ((late - 4.) / 2.).clamp(0., 1.) * 0.85;
    if late > 2. { morning } else { evening }
}

/// Road, metre along it, and whether it goes back, for each vehicle at one moment.
fn places(lengths: impl Iterator<Item = f64>, time: f64, share: f64) -> impl Iterator<Item = (usize, f64, bool)> {
    lengths.enumerate().flat_map(move |(road, long)| {
        (0..(long / APART) as i32).filter_map(move |n| {
            let luck = |k: i32| world::hash2(n, road as i32, k);
            if luck(901) > share {
                return None;
            }
            let back = luck(902) > 0.5;
            let speed = 7. + 6. * luck(903);
            let at = (f64::from(n) + luck(904)) * APART + if back { -time } else { time } * speed;
            Some((road, at.rem_euclid(long), back))
        })
    })
}

impl DistantLayer {
    pub fn new(core: &Core, land: Arc<Land>) -> Self {
        let d = &core.device;
        let buffer = d.create_buffer(&w::BufferDescriptor { label: Some("distant lamps"), size: (MOST * size_of::<Point>()) as u64, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("distant lamps"),
            entries: &[w::BindGroupLayoutEntry { binding: 0, visibility: w::ShaderStages::VERTEX, ty: w::BindingType::Buffer { ty: w::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor { label: Some("distant lamps"), layout: &layout, entries: &[w::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
        let module = core.shader("distant lamps", &[include_str!("distant.wgsl")]);
        let pipeline = core.pipeline(&Paint { groups: &[&layout], cull: None, topology: w::PrimitiveTopology::TriangleStrip, ..Paint::new("distant lamps", &module, Kind::Add) });
        Self { land, hour: 12., points: Vec::with_capacity(MOST), buffer, group, pipeline }
    }
}

impl Layer for DistantLayer {
    fn prepare(&mut self, core: &Core, view: &View, _: &mut Lamps) {
        self.points.clear();
        if view.night < 0.3 {
            return;
        }
        let roads = &self.land.data.roads;
        for (road, along, back) in places(roads.iter().map(|r| (r.x.len() - 1) as f64 * ROAD_STEP), view.time, awake(self.hour)) {
            let r = &roads[road];
            let k = along / ROAD_STEP;
            let i = (k as usize).min(r.x.len() - 2);
            let (a, b) = (DVec3::new(r.x[i], r.y[i], r.z[i]), DVec3::new(r.x[i + 1], r.y[i + 1], r.z[i + 1]));
            if r.built[i] == Built::Tunnel {
                continue;
            }
            let rel = view.rel(a.lerp(b, k - i as f64) + DVec3::Y * 1.4);
            let far = rel.length();
            if !(NEAR..FAR).contains(&far) || rel.dot(view.camera.forward) < 0. {
                continue;
            }
            let way = (b - a).as_vec3().normalize_or_zero() * if back { -1. } else { 1. };
            let facing = -rel.dot(way) / far;
            let there = ((far - NEAR) / 260.).min(1.) * ((FAR - far) / 2500.).min(1.) * ((view.night - 0.3) * 2.).min(1.);
            // Lamps are seen best from ahead. From behind there are two red ones, and from the side the road that they light.
            let ahead = (facing.max(0.).powi(3) * 0.95 + 0.16) * if facing > 0. { 1. } else { 0.6 };
            let tone = if facing < -0.25 { Vec3::new(1., 0.16, 0.07) } else { Vec3::new(1., 0.84, 0.58) };
            self.points.push(Point { at: rel.to_array(), light: ahead * there, tone: tone.extend(0.).to_array() });
            if self.points.len() == MOST {
                break;
            }
        }
        core.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.points));
    }

    fn blend(&self, pass: &mut w::RenderPass) {
        if !self.points.is_empty() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, &self.group, &[]);
            pass.draw(0..4, 0..self.points.len() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_lamps_move_steadily_and_go_home_late() {
        let count = |hour| places([90_000.].into_iter(), 5., awake(hour)).count();
        assert!(count(20.) > 230 && count(1.9) < 70 && count(6.5) > 230, "{} {}", count(20.), count(1.9));
        assert!((awake(23.99) - awake(0.)).abs() < 0.01);
        let (a, b) = (places([5000.].into_iter(), 100., 1.), places([5000.].into_iter(), 101., 1.));
        for (p, q) in a.zip(b) {
            let moved = (p.1 - q.1).abs();
            assert!((7. ..=13.).contains(&moved.min(5000. - moved)));
        }
    }
}
