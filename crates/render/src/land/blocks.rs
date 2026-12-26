//! Houses and roadworks as a few boxes that the vertex shader stretches to size. One home is 200 triangles.
use crate::core::{Family, Instance, Level, Shape};
use glam::DVec2;
use scenery::{Mesh, Vertex};
use world::{Home, Item, ItemKind, ROAD_STEP};

/// Parts of the template, which the shader tells apart.
const WALLS: u32 = 0;
const SLAB: u32 = 1;
const PARAPET: u32 = 2;
const ROOF: u32 = 3;
const GABLE: u32 = 4;
const GALLERY: u32 = 5;
const TANK: u32 = 6;
const STEPS: u32 = 7;
const ITEM: u32 = 8;

/// A box from −1 to 1 across and along and from 0 to 1 upward.
fn cube(m: &mut Mesh, part: u32) {
    for (n, u, v) in [([1., 0., 0.], [0., 0., -1.], [0., 1., 0.]), ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]), ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]), ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]), ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.]), ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.])] {
        let first = m.vertices.len() as u32;
        for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            let p: [f32; 3] = std::array::from_fn(|i| n[i] + u[i] * a + v[i] * b);
            m.vertices.push(Vertex::new([p[0], p[1] * 0.5 + 0.5, p[2]], n, [0.; 2], [255; 4], part));
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
}

/// Both slopes of a roof whose ridge runs along X, seen from above and below, and the walls below its ends.
fn gables(m: &mut Mesh) {
    let mut face = |corners: &[[f32; 3]], part: u32| {
        for turned in [false, true] {
            if turned && part == GABLE {
                continue;
            }
            let first = m.vertices.len() as u32;
            m.vertices.extend(corners.iter().map(|p| Vertex::new(*p, [0., if turned { -1. } else { 1. }, 0.], [0.; 2], [255; 4], part)));
            for k in 1..corners.len() as u32 - 1 {
                m.indices.extend(if turned { [first, first + k + 1, first + k] } else { [first, first + k, first + k + 1] });
            }
        }
    };
    face(&[[-1., 0., 1.], [1., 0., 1.], [1., 1., 0.], [-1., 1., 0.]], ROOF);
    face(&[[1., 0., -1.], [-1., 0., -1.], [-1., 1., 0.], [1., 1., 0.]], ROOF);
    face(&[[1., 0., 1.], [1., 0., -1.], [1., 1., 0.]], GABLE);
    face(&[[-1., 0., -1.], [-1., 0., 1.], [-1., 1., 0.]], GABLE);
}

pub fn meshes() -> Vec<Mesh> {
    let mut flat = Mesh::default();
    for part in [WALLS, SLAB, PARAPET, TANK, STEPS] {
        cube(&mut flat, part);
    }
    let mut steep = Mesh::default();
    for part in [WALLS, SLAB, GALLERY, STEPS] {
        cube(&mut steep, part);
    }
    gables(&mut steep);
    let mut item = Mesh::default();
    cube(&mut item, ITEM);
    // From afar a home is its walls and its roof.
    let mut flat_far = Mesh::default();
    for part in [WALLS, SLAB] {
        cube(&mut flat_far, part);
    }
    let mut steep_far = Mesh::default();
    cube(&mut steep_far, WALLS);
    gables(&mut steep_far);
    vec![flat, steep, item, flat_far, steep_far]
}

pub fn families(shapes: &[Shape]) -> Vec<Family> {
    // The scale of an instance is the ball around it, so that large buildings are seen from farther.
    let family = |levels: &[(usize, f32)]| Family {
        centre: 0.,
        radius: 1.2,
        levels: levels.iter().map(|&(k, until)| Level { shape: shapes[k], until }).collect(),
        casts: [Some(0); 3],
    };
    vec![family(&[(0, 70.), (3, 500.)]), family(&[(1, 70.), (4, 500.)]), family(&[(2, 160.)])]
}

fn heading(hx: f64, hz: f64) -> u32 {
    (hx.atan2(hz).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * 65535.) as u32
}

fn cm(v: f64) -> u32 {
    (v * 100.).round().clamp(0., 65535.) as u32
}

pub fn homes_of(homes: &[Home], corner: DVec2) -> Vec<Instance> {
    let mut out = Vec::with_capacity(homes.len());
    for h in homes {
        let tall = f64::from(h.floors) * world::STOREY + h.foot;
        let steep = matches!(h.style as u8, 2 | 3);
        out.push(Instance {
            at: [(h.x - corner.x) as f32, h.y as f32, (h.z - corner.y) as f32],
            family: u32::from(steep),
            scale: (h.wide.hypot(h.deep) / 2. + 1.).max(tall + 2.) as f32,
            data: [cm(h.wide) | cm(h.deep) << 16, cm(h.foot) | h.floors.min(255) << 16 | (h.style as u32) << 24 | u32::from(h.shop) << 28, heading(h.hx, h.hz) | (h.seed as u32 & 0xffff) << 16],
        });
    }
    out
}

pub fn items_of(items: &[Item], corner: DVec2) -> Vec<Instance> {
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        // The mouth of a tunnel is not on this road, and its lining would hide the hill.
        if matches!(i.kind, ItemKind::Lining | ItemKind::Portal) {
            continue;
        }
        let climb = (i.climb * 10_000.).clamp(-32_000., 32_000.) as i32 as u32 & 0xffff;
        let along = ((i.sample as f64 * ROAD_STEP).rem_euclid(36.) * 7.) as u32;
        out.push(Instance {
            at: [(i.x - corner.x) as f32, i.y as f32, (i.z - corner.y) as f32],
            family: 2,
            scale: (i.wide.hypot(i.long) / 2.).max(i.tall) as f32 + 0.2,
            data: [cm(i.wide) | cm(i.tall) << 16, cm(i.long) | climb << 16, heading(i.hx, i.hz) | (i.kind as u32) << 16 | along.min(255) << 20],
        });
    }
    out
}
