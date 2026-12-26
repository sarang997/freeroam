//! Houses and roadworks as a few boxes that the vertex shader stretches to size. A block of a home is 50 triangles.
use crate::core::{Family, Instance, Level, Shape};
use glam::DVec2;
use scenery::{Mesh, Vertex};
use world::{Building, Home, Item, ItemKind, Land, Roof, ROAD_STEP};

/// Parts of the template, which the shader tells apart.
const WALLS: u32 = 0;
const SLAB: u32 = 1;
const ROOF: u32 = 3;
const GABLE: u32 = 4;
const GALLERY: u32 = 5;
const TANK: u32 = 6;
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
    // Closer by, buildings come from the town layer, so these only have what is seen from afar.
    let mut flat = Mesh::default();
    for part in [WALLS, SLAB, TANK] {
        cube(&mut flat, part);
    }
    let mut steep = Mesh::default();
    for part in [WALLS, GALLERY] {
        cube(&mut steep, part);
    }
    gables(&mut steep);
    let mut item = Mesh::default();
    cube(&mut item, ITEM);
    vec![flat, steep, item]
}

/// Number of the family of roadworks. Those before it are buildings.
pub const ITEMS: u32 = 2;

pub fn families(shapes: &[Shape]) -> Vec<Family> {
    // The scale of an instance is the ball around it, so that large buildings are seen from farther.
    let family = |shape: usize, until: f32| Family { centre: 0., radius: 1.2, levels: vec![Level { shape: shapes[shape], until }], casts: [Some(0); 3] };
    vec![family(0, 500.), family(1, 500.), family(2, 160.)]
}

/// The paints of buildings for the shader, which are those of their plans.
pub fn palette() -> String {
    let list = |name: &str, all: &[[u8; 3]]| {
        let rows: Vec<String> = all.iter().map(|c| { let [r, g, b] = c.map(|v| (f32::from(v) / 255.).powf(2.2)); format!("vec3f({r:.4}, {g:.4}, {b:.4})") }).collect();
        format!("const {name} = array<vec3f, {}>({});\n", all.len(), rows.join(", "))
    };
    list("PAINTS", &world::PAINTS) + &list("SHEETS", &world::SHEETS)
}

fn heading(hx: f64, hz: f64) -> u32 {
    (hx.atan2(hz).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * 65535.) as u32
}

fn cm(v: f64) -> u32 {
    (v * 100.).round().clamp(0., 65535.) as u32
}

/// One box with its roof for each block of a building.
pub fn homes_of(land: &Land, homes: &[Home], corner: DVec2) -> Vec<Instance> {
    let mut out = Vec::with_capacity(homes.len() * 2);
    for h in homes {
        let b = Building::new(land, h);
        for m in &b.masses {
            let (x, z) = b.world((m.x0 + m.x1) / 2., (m.z0 + m.z1) / 2.);
            let foot = if m.from == 0 { h.foot } else { 0. };
            let tall = f64::from(m.floors) * world::STOREY + foot;
            let turn = (h.hx.atan2(h.hz).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * 4096.) as u32 & 4095;
            let bits = (cm(foot)).min(4095) | m.floors.min(15) << 12 | (h.style as u32) << 16 | b.paint_number << 20 | b.sheet_number << 24;
            let bits = bits | (m.roof as u32) << 28 | u32::from(h.shop && m.from == 0) << 30 | u32::from(m.along) << 31;
            out.push(Instance {
                at: [(x - corner.x) as f32, (h.y + f64::from(m.from) * world::STOREY) as f32, (z - corner.y) as f32],
                family: u32::from(m.roof != Roof::Flat),
                scale: (m.wide().hypot(m.deep()) / 2. + 1.).max(tall + 2.) as f32,
                data: [cm(m.wide()) | cm(m.deep()) << 16, bits, turn | ((b.pitch * 16.).round() as u32).min(15) << 12 | (h.seed as u32 & 0xffff) << 16],
            });
        }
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
            family: ITEMS,
            scale: (i.wide.hypot(i.long) / 2.).max(i.tall) as f32 + 0.2,
            data: [cm(i.wide) | cm(i.tall) << 16, cm(i.long) | climb << 16, heading(i.hx, i.hz) | (i.kind as u32) << 16 | along.min(255) << 20],
        });
    }
    out
}
