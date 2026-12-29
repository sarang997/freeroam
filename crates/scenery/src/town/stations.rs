//! A forecourt uses the same road-local frame as the traffic and collision boxes.
//! Local +z faces the road. The apron follows the grade of the approach.
use super::mesh::{paint, side::*, Glow, MeshMaker, Paint};
use super::skins::Skin;
const WHITE: Paint = paint(Skin::METAL, [234, 238, 234]);
const BLUE: Paint = paint(Skin::METAL, [16, 67, 136]);
const ORANGE: Paint = paint(Skin::METAL, [255, 117, 22]);
const INK: Paint = paint(Skin::METAL, [19, 31, 40]);
const SUN: Paint = paint(Skin::METAL, [252, 197, 42]);

pub fn build(a: &world::Station, [x0, z0]: [f64; 2], seed: u8, near: bool, m: &mut MeshMaker) {
    let (x, z) = (a.x - x0, a.z - z0);
    let first = m.mesh.vertices.len();
    m.begin(x, a.y, z, -a.hz, a.hx, seed);
    m.loose = 0;
    m.inside = false;
    m.glow = Glow::None;
    let back = a.office();
    let width = [12.8, 10.4, 11.2][a.style];
    let depth = back - 4.;
    apron(m, back, near);
    let center = -1.4 - depth / 2.;
    m.cube([0., 4.65, center], [width, 0.26, depth], WHITE, ALL);
    m.cube([0., 5.04, center], [width + 0.08, 0.62, depth + 0.08], BLUE, ALL);
    m.glow = Glow::Dusk;
    m.cube([0., 4.77, center], [width + 0.14, 0.105, depth + 0.14], ORANGE, ALL);
    sign(m, -1.34);
    m.glow = Glow::None;
    for i in 0..a.lanes {
        let lane = -a.lane(i);
        let c = if i == a.last() { BLUE } else { paint(Skin::METAL, [0, 151, 92]) };
        let d = lane - 2.;
        m.cube([0., 0.1, d], [6.2, 0.18, 0.98], SUN, ALL);
        for u in [-2.65, 2.65] {
            m.cube([u, 2.36, d], [0.38, 4.52, 0.38], WHITE, ALL);
            m.cube([u, 0.67, d], [0.42, 1., 0.42], BLUE, ALL);
            m.cube([u, 1.21, d], [0.43, 0.11, 0.43], ORANGE, ALL);
            m.glow = Glow::Dusk;
            m.cube([u, 4.5, lane], [1.24, 0.06, 0.46], WHITE, ALL);
            m.glow = Glow::None;
        }
        m.cube([0., 0.62, d], [0.87, 0.88, 0.7], BLUE, ALL);
        m.cube([0., 1.49, d], [0.89, 0.88, 0.74], WHITE, ALL);
        m.cube([0., 1.87, d], [0.95, 0.18, 0.78], c, ALL);
        if !near {
            continue;
        }
        for k in -5..=5 {
            m.cube([k as f64 * 0.56, 0.12, d], [0.28, 0.14, 0.99], INK, ALL);
        }
        m.cube([0., 1.51, d + 0.38], [0.64, 0.37, 0.04], INK, ALL);
        m.glow = Glow::Always;
        for h in [1.46, 1.57] {
            m.cube([0., h, d + 0.41], [0.44, 0.062, 0.016], paint(Skin::METAL, [79, 205, 162]), ALL);
        }
        m.glow = Glow::None;
        for side in [-1., 1.] {
            let path = [[0.44, 1.8], [0.73, 1.68], [0.87, 0.67], [0.79, 0.4], [0.65, 0.37], [0.54, 0.55], [0.49, 1.1]];
            for q in path.windows(2) {
                let pt = |v: [f64; 2]| [side * v[0], v[1], d + 0.23];
                m.beam(pt(q[0]), pt(q[1]), 0.04, 0.04, INK, true);
            }
            m.cube([side * 0.49, 1.18, d + 0.23], [0.09, 0.25, 0.1], c, ALL);
            m.cube([0., 0.053, lane + side * 1.54], [8., 0.018, 0.09], WHITE, ALL);
            // Short bars mark each end. Either end of the lane may receive a vehicle.
            for x in [-4.1, 4.1] {
                m.cube([x, 0.054, lane + side * 1.24], [0.12, 0.019, 0.68], WHITE, ALL);
            }
        }

        m.drum([2., 0.2, d], 0.144, 0.62, 10, paint(Skin::METAL, [208, 34, 14]), 1.);
        m.cube([2., 0.85, d], [0.2, 0.1, 0.1], INK, ALL);
    }
    let b = -back;
    m.cube([0., 1.48, b], [8., 3.42, 4.2], paint(Skin::PLASTER, [237, 220, 186]), ALL);
    m.cube([0., 0.37, b], [8.06, 0.83, 4.26], paint(Skin::STONE, [147, 137, 122]), ALL);
    m.cube([0., 3.29, b], [8.62, 0.24, 4.98], if a.style == 0 { BLUE } else { paint(Skin::TIN, [122, 51, 32]) }, ALL);
    m.cube([0., 1.25, b + 2.14], [1.18, 2.44, 0.1], paint(Skin::DOOR, [105, 66, 47]), ALL);
    for x in [-2.35, 2.35] {
        m.cube([x, 1.65, b + 2.12], [2.42, 1.49, 0.1], paint(Skin::WINDOW_MODERN, [148, 188, 210]), ALL);
        m.cube([x, 0.9, b + 2.23], [2.64, 0.1, 0.28], WHITE, ALL);
    }
    // The tall sign stands at the back of the lot, clear of the tanker turn.
    let xsign = -13.;
    m.cube([xsign, 3., b], [1.84, 6.35, 0.56], BLUE, ALL);
    m.cube([xsign, 1.72, b], [1.86, 2.95, 0.58], WHITE, ALL);
    m.glow = Glow::Dusk;
    for h in [3.24, 6.12] {
        m.cube([xsign, h, b], [1.9, 0.12, 0.63], ORANGE, ALL);
    }
    for x in [xsign - 0.23, xsign + 0.23] {
        for s in [-1., 1.] {
            m.beam([x + 0.51 * s, 4.98, b + 0.32], [x, 5.8, b + 0.32], 0.135, 0.135, ORANGE, true);
        }
    }
    for (h, c) in [(3.78, WHITE), (4.39, paint(Skin::METAL, [81, 225, 146]))] {
        // Dispenser pictograms on the totem.
        m.cube([xsign - 0.15, h, b + 0.31], [0.36, 0.48, 0.05], c, ALL);
        m.cube([xsign - 0.15, h - 0.23, b + 0.31], [0.49, 0.06, 0.05], c, ALL);
        m.beam([xsign, h, b + 0.31], [xsign + 0.27, h - 0.14, b + 0.31], 0.052, 0.05, c, true);
        m.cube([xsign + 0.26, h + 0.03, b + 0.31], [0.06, 0.37, 0.05], c, ALL);
        m.cube([xsign - 0.15, h + 0.092, b + 0.35], [0.26, 0.13, 0.05], INK, ALL);
    }
    m.cube([0., 2.94, b + 2.16], [1.33, 0.09, 0.14], paint(Skin::METAL, [255, 219, 154]), ALL);
    m.glow = Glow::None;
    if a.style == 0 {
        // Black rooftop tank, retaining straps and a small service pipe.
        m.drum([2.8, 3.41, b], 0.64, 1.32, 12, INK, 0.94);
        for h in [3.68, 4.29, 4.63] {
            m.drum([2.8, h, b], 0.66, 0.05, 12, paint(Skin::METAL, [66, 75, 84]), 1.);
        }
        m.drum([2.8, 4.72, b], 0.28, 0.12, 12, INK, 1.);
        m.beam([2.8, 3.6, b], [3.76, 3.6, b], 0.07, 0.07, WHITE, true);
        m.beam([3.76, 3.6, b], [3.76, 3.3, b], 0.07, 0.07, WHITE, true);
    } else {
        let roof = if a.style == 1 { paint(Skin::TIN, [68, 126, 103]) } else { paint(Skin::SLATE, [98, 100, 104]) };
        let ridge = if a.style == 1 { 4.33 } else { 4.98 };
        for s in [-1., 1.] {
            m.quad_both([[-4.48, 3.34, b + s * 2.54], [4.48, 3.34, b + s * 2.54], [4.48, ridge, b], [-4.48, ridge, b]], roof);
            for x in [-4.32, 4.32] {
                m.beam([x, 3.34, b + s * 2.54], [x, ridge, b], 0.15, 0.18, paint(Skin::PLANKS, [116, 78, 47]), true);
            }
        }
    }
    // Correct the shared origin for the grade once, while compiling this tile.
    for v in &mut m.mesh.vertices[first..] {
        let u = (v.position[0] as f64 - x) * a.hx + (v.position[2] as f64 - z) * a.hz;
        v.position[1] += (u * a.slope) as f32;
    }
}

// A jointed, chamfered concrete pad inside the wider tarmac turnout.
// Everything lies on the shared surveyed plane, including the paint.
fn apron(m: &mut MeshMaker, back: f64, near: bool) {
    let concrete = paint(Skin::CONCRETE, [154, 151, 143]);
    let seam = paint(Skin::CONCRETE, [89, 85, 76]);
    let mut edge = |front: f64, rear: f64, w0: f64, w1: f64| {
        m.quad(
            [[-w0, 0.043, -front], [w0, 0.043, -front], [w1, 0.043, -rear], [-w1, 0.043, -rear]],
            [-w0 / 3., front / 3., w0 / 3., rear / 3.],
            concrete,
        );
    };
    edge(2.72, 5.6, 14., 16.8);
    edge(5.6, back - 1., 16.8, 16.8);
    edge(back - 1., back + 2.55, 16.8, 13.25);
    // Interrupted edging and flush drains along the two entrances.
    for side in [-1., 1.] {
        for n in -6..=6 {
            let u = n as f64 * 1.72;
            let tint = if n % 2 == 0 { SUN } else { INK };
            m.cube([u, 0.095, if side < 0. { -2.28 } else { -(back + 2.62) }], [1.72, 0.28, 0.29], tint, ALL);
        }
        if !near {
            continue;
        }
        let width = back - 6.6;
        m.cube([16.86 * side, 0.029, -5.65 - width / 2.], [0.29, 0.038, width], seam, ALL);
        for k in 0..(width / 0.26) as i32 {
            m.cube([16.86 * side, 0.049, -5.8 - 0.26 * k as f64], [0.225, 0.007, 0.07], INK, T);
        }
        for k in 0..4 {
            m.cube([side * (1.96 + 3.92 * k as f64), 0.045, -(back + 4.) / 2.], [0.026, 0.005, back - 4.], seam, T);
        }
        for k in 0..5 {
            m.cube([side * (11.9 + k as f64 * 0.68), 0.051, -3.05 - k as f64 * 0.68], [0.44, 0.009, 0.13], WHITE, T);
        }
    }
    if near {
        for k in 1..=((back - 3.) / 4.) as i32 {
            m.cube([0., 0.045, -(3. + 4. * k as f64)], [32.8, 0.004, 0.025], seam, T);
        }
    }
}

// Seven small vector letters on the fascia. No font texture or extra draw.
fn sign(m: &mut MeshMaker, z: f64) {
    let letters: &[&[(i32, i32)]] = &[
        &[(4, 6), (0, 6), (0, 3), (4, 3), (4, 0), (0, 0)],
        &[(0, 0), (0, 6), (-1, 0), (4, 0), (4, 6), (-1, 0), (0, 3), (4, 3)],
        &[(2, 0), (2, 6)],
        &[(0, 0), (0, 6), (-1, 0), (4, 6), (0, 3), (4, 0)],
        &[(0, 0), (0, 6), (-1, 0), (4, 0), (4, 6), (-1, 0), (0, 3), (4, 3)],
        &[(0, 0), (2, 6), (4, 0), (-1, 0), (1, 2), (3, 2)],
        &[(0, 0), (0, 6), (4, 6), (4, 3), (0, 3), (-1, 0), (1, 3), (4, 0)],
    ];
    for (i, l) in letters.iter().enumerate() {
        for q in l.windows(2) {
            if q[0].0 < 0 || q[1].0 < 0 {
                continue;
            }
            let at = |(x, y): (i32, i32)| [(i as f64 * 7. + x as f64 - 22.) * 0.063, 4.91 + y as f64 * 0.057, z];
            m.beam(at(q[0]), at(q[1]), 0.054, 0.054, WHITE, true);
        }
    }
    for x in [-2.1, -1.86] {
        for s in [-1., 1.] {
            m.beam([x + 0.24 * s, 4.91, z], [x, 5.27, z], 0.067, 0.067, ORANGE, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forecourts_have_sound_geometry_at_both_distances() {
        for (style, lanes) in [(0, 3), (1, 2), (2, 2)] {
            let a = world::Station {
                road: 0,
                way: 1,
                s: 0.,
                x: 10.,
                y: 190.,
                z: 24.,
                hx: 0.6,
                hz: 0.8,
                paved: 4.,
                slope: -0.04,
                lanes,
                style,
            };
            for near in [true, false] {
                let mut m = MeshMaker::new(128.);
                build(&a, [0., 0.], 0, near, &mut m);
                let built = m.done();
                super::super::check::sound(&built.mesh, "fuel");
                assert!(built.mesh.indices.len() / 3 < if near { 4000 } else { 2000 });
            }
        }
    }
}
