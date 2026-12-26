//! Boulders: a ball cut by random planes, as in `rock.ts`, with softer edges, cracks and steps in the finer level.
//!
//! The vertices of a boulder hold a fine normal (see `models::fine_normal`), how open the place is in the alpha of
//! the colour, and grey in its colour, which darkens cracks. `uv` is unused: rock is textured by its place. In `material`,
//! the lowest byte is how much moss or snow may lie there, from 0 to 255.
use super::shapes::Plant;
use super::space::{add, cross, dot, length, sub, unit, V3};
use crate::models::pack_fine_normal;
use crate::{Mesh, Vertex};
use rayon::prelude::*;
use std::collections::HashMap;
use world::{hash2, value_noise};

/// Outlines, the same as in the original.
pub const BOULDER_SHAPES: usize = 3;
/// Each outline comes in this many surfaces.
pub const BOULDER_SKINS: usize = 2;
pub const BOULDERS: usize = BOULDER_SHAPES * BOULDER_SKINS;

/// Which boulder stands for a plant of the kind `Boulder`. `luck` runs from 0 to 1.
pub fn boulder_of(luck: f64) -> usize {
    let outline = (luck * 97.).floor() as usize % BOULDER_SHAPES;
    outline * BOULDER_SKINS + usize::from((luck * 211.).fract() < 0.5)
}

pub fn build_boulders() -> Vec<Plant> {
    (0..BOULDERS).into_par_iter().map(|b| Plant { near: build_boulder(b, 4), middle: build_boulder(b, 2) }).collect()
}

/// Points of a ball whose triangles were divided in four `detail` times, on 20 to start with.
pub fn ball(detail: u32) -> (Vec<V3>, Vec<[u32; 3]>) {
    let t = (1. + 5f32.sqrt()) / 2.;
    let mut points: Vec<V3> =
        [[-1., t, 0.], [1., t, 0.], [-1., -t, 0.], [1., -t, 0.], [0., -1., t], [0., 1., t], [0., -1., -t], [0., 1., -t], [t, 0., -1.], [t, 0., 1.], [-t, 0., -1.], [-t, 0., 1.]].map(unit).to_vec();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..detail {
        let mut halves: HashMap<(u32, u32), u32> = HashMap::new();
        let mut half = |a: u32, b: u32| {
            *halves.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push(unit(add(points[a as usize], points[b as usize], 1.)));
                points.len() as u32 - 1
            })
        };
        faces = faces
            .iter()
            .flat_map(|&[a, b, c]| {
                let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
                [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
            })
            .collect();
    }
    (points, faces)
}

fn noise(p: V3, scale: f32, seed: i32) -> f32 {
    // Three flat noises make one that has no direction.
    let v = |a: f32, b: f32, s: i32| value_noise(f64::from(a * scale) + 31., f64::from(b * scale) + 17., s) as f32;
    (v(p[0], p[1], seed) + v(p[1], p[2], seed + 1) + v(p[2], p[0], seed + 2)) / 1.5 - 1.
}

fn build_boulder(boulder: usize, detail: u32) -> Mesh {
    let (shape, skin) = ((boulder / BOULDER_SKINS) as i32, (boulder % BOULDER_SKINS) as i32);
    let planes: Vec<(V3, f32)> = (0..13)
        .map(|i| {
            let (a, h) = (hash2(i, shape, 501) * std::f64::consts::TAU, hash2(i, shape, 502));
            let y = h * 1.7 - 0.7;
            let r = (1. - y * y).max(0.).sqrt();
            (unit([(a.cos() * r) as f32, y as f32, (a.sin() * r) as f32]), 0.66 + (h * 7.).fract() as f32 * 0.26)
        })
        .collect();
    let seed = 503 + shape * 40 + skin * 13;
    // How far the surface lies from the middle in one direction.
    let surface = |d: V3| -> V3 {
        let mut far = 1.04f32;
        for (n, away) in &planes {
            let toward = dot(d, *n);
            if toward > 0.05 {
                let cut = away / toward;
                // Edges are worn round: a soft minimum instead of a sharp one.
                let h = (0.5 + 0.5 * (far - cut) / 0.07).clamp(0., 1.);
                far = far + (cut - far) * h - 0.07 * h * (1. - h);
            }
        }
        let p = d.map(|v| v * far);
        // Bedding runs through the whole block at a tilt, and weather has eaten the softer layers.
        let tilt = unit([0.3 + skin as f32 * 0.35, 1., 0.22 - shape as f32 * 0.2]);
        let bed = dot(p, tilt) * (5. + skin as f32 * 3.) + noise(p, 1.4, seed + 20) * 0.9;
        let ledge = (bed.fract().abs() - 0.5).abs() * 2.;
        let crack = (1. - (noise(p, 2.1, seed + 5).abs() * 7.).min(1.)).powi(2);
        let rough = noise(p, 1.9, seed) * 0.05 + noise(p, 4.3, seed + 3) * 0.026 + noise(p, 9.7, seed + 7) * 0.011;
        far *= 1. + rough - crack * 0.05 - (1. - ledge).powi(3) * 0.035;
        let p = d.map(|v| v * far);
        [p[0], p[1] * 0.94, p[2] * (0.84 + shape as f32 * 0.09)]
    };
    let (points, faces) = ball(detail);
    let mut mesh = Mesh::default();
    for d in &points {
        let at = surface(*d);
        // Normals come from the full surface even on the coarse one, so that both are lit alike.
        let side = unit(cross(*d, if d[1].abs() > 0.9 { [1., 0., 0.] } else { [0., 1., 0.] }));
        let other = cross(*d, side);
        let bump = |e: f32| -> V3 {
            let near = |s: V3, k: f32| surface(unit(add(*d, s, k)));
            unit(cross(sub(near(side, e), near(side, -e)), sub(near(other, e), near(other, -e))))
        };
        let (fine, wide) = (bump(0.012), bump(0.16));
        let normal = unit(add(fine, wide, 0.55));
        // Hollows are darker: the surface lies under the mean of what is around it.
        let ring = [side, other, side.map(|v| -v), other.map(|v| -v)].map(|s| length(surface(unit(add(*d, s, 0.13))))).iter().sum::<f32>() / 4.;
        let hollow = ((ring - length(at)) * 7.).clamp(-0.4, 1.);
        let open = ((0.62 + normal[1] * 0.3 + (at[1] + 0.3) * 0.2).clamp(0.2, 1.) * (1. - hollow.max(0.) * 0.6)).clamp(0.05, 1.);
        let grey = (0.86 + noise(at, 2.6, seed + 11) * 0.13 - hollow * 0.18).clamp(0.4, 1.);
        let lies = ((normal[1] - 0.45) * 1.9).clamp(0., 1.) * (0.6 + noise(at, 2.2, seed + 15) * 0.5).clamp(0., 1.);
        let byte = |v: f32| (v * 255.).round() as u8;
        let mut v = Vertex::new(at, normal, [0.; 2], [byte(grey), byte(grey), byte(grey), byte(open)], u32::from(byte(lies)));
        v.normal = pack_fine_normal(normal);
        mesh.vertices.push(v);
    }
    mesh.indices = faces.into_iter().flatten().collect();
    mesh
}
