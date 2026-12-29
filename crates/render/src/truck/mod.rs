//! The player's 4x4 as it was modelled. Wheels, hubs, axles and springs follow the suspension of the simulation.
use crate::core::{array_texture, pool, Core, Kind, Lamp, Lamps, Layer, Mips, Paint, Shape, View, VERTEX};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, EulerRot, Mat4, Quat, Vec3, Vec4};
use wgpu as w;

/// Where everything about the truck is, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub at: DVec3,
    pub turn: Quat,
    /// How far each wheel stands above its place at rest, its steering and its roll. Front left, front right, rear left,
    /// rear right.
    pub wheels: [[f32; 3]; 4],
    /// Places of the wheels at rest, across and along, and metres between left and right.
    pub places: [[f32; 2]; 4],
    pub braking: bool,
    pub reversing: bool,
    /// Headlamps, high beam with the lamps on the roof, and the indicators on the left and right. All from 0 to 1.
    pub low: f32,
    pub high: f32,
    pub amber: [f32; 2],
    /// 0 to 1.
    pub dust: f32,
    pub paint: Vec3,
    pub dents: [[f32; 4]; 2],
}

const PARTS: usize = 17;
const SPRING_X: f32 = 0.5;
const SPRING_TOP: f32 = 0.28;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Truck {
    parts: [Mat4; PARTS],
    paint: Vec4,
    /// Headlamps, stop lamps, reversing lamps, and the lamps on the roof.
    lamps: Vec4,
    /// Indicators on the left and right.
    amber: Vec4,
    dents: [[f32; 4]; 2],
}

pub struct TruckLayer {
    vertices: w::Buffer,
    indices: w::Buffer,
    shapes: Vec<Shape>,
    data: w::Buffer,
    group: w::BindGroup,
    solid: w::RenderPipeline,
    glass: w::RenderPipeline,
    shadow: w::RenderPipeline,
    pub pose: Option<Pose>,
}

impl TruckLayer {
    pub fn new(core: &Core) -> anyhow::Result<Self> {
        let truck = scenery::models::Truck::load()?;
        let mut meshes: Vec<_> = truck.parts().into_iter().map(|(_, m)| m.clone()).collect();
        for i in 0..3 { meshes.push(crate::crumple::panels(&meshes[i])); }
        let (vertices, indices, shapes) = pool(&core.device, "truck", &meshes);
        let occlusion = array_texture(&core.device, &core.queue, "truck occlusion", &truck.occlusion, Mips::Average);
        let d = &core.device;
        let data = d.create_buffer(&w::BufferDescriptor { label: Some("truck"), size: size_of::<Truck>() as u64, usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, mapped_at_creation: false });
        let layout = d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("truck"),
            entries: &[
                w::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: w::ShaderStages::VERTEX_FRAGMENT,
                    ty: w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                w::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Texture { sample_type: w::TextureSampleType::Float { filterable: true }, view_dimension: w::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
            ],
        });
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("truck"),
            layout: &layout,
            entries: &[w::BindGroupEntry { binding: 0, resource: data.as_entire_binding() }, w::BindGroupEntry { binding: 1, resource: w::BindingResource::TextureView(&occlusion) }],
        });
        let shader = core.shader("truck", &[include_str!("../crumple.wgsl"), include_str!("truck.wgsl")]);
        let make = |kind, fragment| core.pipeline(&Paint { groups: &[&layout], buffers: &[VERTEX], fragment, ..Paint::new("truck", &shader, kind) });
        Ok(Self {
            solid: make(Kind::Opaque, Some("fragment")),
            glass: make(Kind::Blend, Some("glass_fragment")),
            shadow: make(Kind::Shadow, None),
            vertices,
            indices,
            shapes,
            data,
            group,
            pose: None,
        })
    }

    /// What its small lamps throw on the road after dark.
    fn shine(&self, p: &Pose, night: f32, lamps: &mut Lamps) {
        if night < 0.05 {
            return;
        }
        let mut push = |x: f32, y: f32, z: f32, colour: Vec3, reach: f32| lamps.push(Lamp { at: p.at + (p.turn * Vec3::new(x, y, z)).as_dvec3(), colour: colour * night, reach, toward: Vec3::ZERO, edge: 0. });
        for (side, lit) in [(1., p.amber[0]), (-1., p.amber[1])] {
            if lit > 0.02 {
                for z in [2.25, -2.3] {
                    push(side * 0.95, 0.35, z, Vec3::new(1., 0.36, 0.03) * lit * 0.8, 5.);
                }
            }
        }
        let red = if p.braking { 1. } else { p.low * 0.05 };
        if red > 0.02 {
            let at = p.at + (p.turn * Vec3::new(0., 0.4, -2.65)).as_dvec3();
            lamps.push(Lamp::tail(at, p.turn * Vec3::Z, red * night));
        }
    }

    fn paint(&self, pass: &mut w::RenderPass, pipeline: &w::RenderPipeline, list: &[(usize, std::ops::Range<u32>)]) {
        if self.pose.is_none() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
        for (shape, parts) in list {
            let bent = *shape < 3 && self.pose.is_some_and(|p| p.dents[0][3] != 0.);
            let s = self.shapes[if bent { self.shapes.len() - 3 + *shape } else { *shape }];
            pass.draw_indexed(s.first..s.first + s.count, s.base, parts.clone());
        }
    }
}

/// Matrices of all parts: body, glass, five wheels, four hubs, two axles, four springs.
fn parts_of(p: &Pose) -> [Mat4; PARTS] {
    let mut out = [Mat4::IDENTITY; PARTS];
    let track = p.places[0][0] - p.places[1][0];
    let back = Mat4::from_rotation_y(std::f32::consts::PI);
    for axle in 0..2 {
        let (left, right) = (p.wheels[axle * 2][0], p.wheels[axle * 2 + 1][0]);
        // Solid axles lean with their wheels.
        let lean = (left - right).atan2(track);
        let z = p.places[axle * 2][1];
        out[11 + axle] = Mat4::from_rotation_translation(Quat::from_rotation_z(lean), Vec3::new(0., (left + right) / 2., z));
        for side in 0..2 {
            let i = axle * 2 + side;
            let [up, steer, spin] = p.wheels[i];
            let mut hub = Mat4::from_rotation_translation(Quat::from_euler(EulerRot::ZYX, lean, steer, 0.), Vec3::new(p.places[i][0], up, z));
            let mut wheel = hub * Mat4::from_rotation_x(spin);
            // The modelled face points left, so right-hand parts are turned around.
            if side == 1 {
                (hub, wheel) = (hub * back, wheel * back);
            }
            out[2 + i] = wheel;
            out[7 + i] = hub;
            let x = SPRING_X.copysign(p.places[i][0]);
            let foot = (left + right) / 2. + x / track * (left - right) + 0.03;
            out[13 + i] = Mat4::from_translation(Vec3::new(x, foot, z)) * Mat4::from_scale(Vec3::new(1., (SPRING_TOP - foot).max(0.05), 1.));
        }
    }
    // The spare faces backwards on its carrier.
    out[6] = Mat4::from_translation(Vec3::new(0., 0.6, -2.055)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
    out
}

impl Layer for TruckLayer {
    fn prepare(&mut self, core: &Core, view: &View, lamps: &mut Lamps) {
        let Some(p) = &self.pose else { return };
        let body = Mat4::from_rotation_translation(p.turn, view.rel(p.at));
        // Lenses catch some daylight.
        let glass = 0.002 + 0.118 * (1. - view.night);
        self.shine(p, view.night, lamps);
        let truck = Truck {
            parts: parts_of(p).map(|m| body * m),
            paint: p.paint.extend(p.dust),
            lamps: Vec4::new(
                glass * 4. + p.low * (2. + view.night * 3.5),
                if p.braking { 3.5 } else { glass + p.low * (0.15 + view.night * 0.85) },
                if p.reversing { 2. } else { 0.02 },
                glass * 4. + p.high * (2.5 + view.night * 4.),
            ),
            dents: p.dents,
            amber: Vec4::new(glass + p.amber[0] * 4.2, glass + p.amber[1] * 4.2, 0., 0.),
        };
        core.queue.write_buffer(&self.data, 0, bytemuck::bytes_of(&truck));
    }

    fn cast(&self, pass: &mut w::RenderPass, _: usize) {
        self.paint(pass, &self.shadow, &[(1, 0..1), (4, 2..7), (6, 11..13)]);
    }

    fn draw(&self, pass: &mut w::RenderPass) {
        self.paint(pass, &self.solid, &[(0, 0..1), (3, 2..7), (5, 7..11), (6, 11..13), (7, 13..17)]);
    }

    fn blend(&self, pass: &mut w::RenderPass) {
        self.paint(pass, &self.glass, &[(2, 1..2)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(wheels: [[f32; 3]; 4]) -> Pose {
        let places = [[0.81, 1.3], [-0.81, 1.3], [0.81, -1.3], [-0.81, -1.3]];
        Pose { at: DVec3::ZERO, turn: Quat::IDENTITY, wheels, places, braking: false, reversing: false, low: 0., high: 0., amber: [0.; 2], dust: 0., paint: Vec3::ONE, dents: [[0.; 4]; 2] }
    }

    #[test]
    fn wheels_stand_where_the_suspension_puts_them() {
        let m = parts_of(&pose([[0.1, 0.3, 1.], [-0.05, 0.3, 1.], [0., 0., 0.], [0., 0., 0.]]));
        assert!((m[2].w_axis.truncate() - Vec3::new(0.81, 0.1, 1.3)).length() < 1e-6);
        assert!((m[3].w_axis.truncate() - Vec3::new(-0.81, -0.05, 1.3)).length() < 1e-6);
        // Steering to the left turns the front of a wheel toward +X.
        assert!((m[7] * Vec4::Z).x > 0.25);
        // Faces of both wheels point outward.
        assert!((m[2] * Vec4::X).x > 0.9 && (m[3] * Vec4::X).x < -0.9);
    }
}
