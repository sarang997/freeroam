//! What lies and stands between houses: trodden ways with steps, dry stone walls, poles and their wires.
use super::{Finish, Ground};
use crate::town::mesh::{paint, side::*, Glow, MeshMaker};
use crate::town::skins::Skin;
use world::{hash2, Post, PostKind, Surroundings};

type At = (f64, f64);

/// Lays the ways and walls of one house. They come and go together with it.
pub fn surround(s: &Surroundings, corner: [f64; 2], number: u8, finish: Finish, ground: Ground, m: &mut MeshMaker) {
    m.begin(-corner[0], 0., -corner[1], 0., 1., number);
    for [a, b] in &s.ways {
        way(*a, *b, finish, ground, m);
    }
    for [a, b] in &s.walls {
        wall(*a, *b, ground, m);
    }
}

/// Stone paving that follows the hill, in steps where it is steep.
fn way(a: At, b: At, finish: Finish, ground: Ground, m: &mut MeshMaker) {
    let long = (b.0 - a.0).hypot(b.1 - a.1);
    if long < 1. {
        return;
    }
    let (u, n) = (((b.0 - a.0) / long, (b.1 - a.1) / long), ((b.1 - a.1) / long, -(b.0 - a.0) / long));
    let near = finish == Finish::Near;
    let count = (long / if near { 1.3 } else { 3.2 }).ceil() as usize;
    let half = 0.62;
    let seed = (a.0 * 3. + a.1) as i32;
    // It winds a little between its ends.
    let bend = (hash2(seed, 1, 979) - 0.5) * long * 0.16;
    let at = |k: usize| {
        let t = k as f64 / count as f64;
        let off = (t * std::f64::consts::PI).sin() * bend;
        (a.0 + u.0 * long * t + n.0 * off, a.1 + u.1 * long * t + n.1 * off)
    };
    let side = |p: At, s: f64| (p.0 + n.0 * s, p.1 + n.1 * s);
    let high = |p: At| [-half, 0., half].into_iter().map(|s| { let q = side(p, s); ground(q.0, q.1) }).fold(f64::NEG_INFINITY, f64::max) + 0.07;
    let look = paint(Skin::RUBBLE, [182, 170, 150]);
    let mut slab = |p: At, q: At, y0: f64, y1: f64, v: f64| {
        let step = (q.0 - p.0).hypot(q.1 - p.1);
        let ([pl, pr], [ql, qr]) = ([side(p, -half), side(p, half)], [side(q, -half), side(q, half)]);
        let v3 = |p: At, y: f64| [p.0, y, p.1];
        m.quad([v3(pl, y0), v3(ql, y1), v3(qr, y1), v3(pr, y0)], [v / 3., 0., (v + step) / 3., half * 2. / 3.], look);
        for (p, q, y0, y1) in [(pl, ql, y0, y1), (qr, pr, y1, y0)] {
            m.quad_open([v3(p, y0 - 0.6), v3(q, y1 - 0.6), v3(q, y1), v3(p, y0)], [v / 3., 0.2, (v + step) / 3., 0.], look, [0.5, 0.9]);
        }
        // The riser that is seen from below.
        for (l, r, y) in [(pr, pl, y0), (ql, qr, y1)] {
            m.quad_open([v3(l, y - 0.5), v3(r, y - 0.5), v3(r, y), v3(l, y)], [0., 0.16, half * 2. / 3., 0.], look, [0.5, 0.85]);
        }
    };
    let heights: Vec<f64> = (0..=count).map(|k| high(at(k))).collect();
    let mut v = 0.;
    for k in 0..count {
        let (p, q, y0, y1) = (at(k), at(k + 1), heights[k], heights[k + 1]);
        let step = (q.0 - p.0).hypot(q.1 - p.1);
        let climb = y1 - y0;
        // Cliffs have no way across them.
        if climb.abs() > step * 1.5 {
            continue;
        }
        if near && climb.abs() > 0.3 {
            let steps = (climb.abs() / 0.2).ceil();
            for s in 0..steps as i32 {
                let (t0, t1) = (f64::from(s) / steps, f64::from(s + 1) / steps);
                let between = |t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                let y = y0 + climb * if climb > 0. { t1 } else { t0 };
                slab(between(t0), between(t1), y, y, v + step * t0);
            }
        } else {
            slab(p, q, y0, y1, v);
        }
        v += step;
    }
}

/// Stones piled up without mortar.
fn wall(a: At, b: At, ground: Ground, m: &mut MeshMaker) {
    let (ya, yb) = (ground(a.0, a.1), ground(b.0, b.1));
    let long = (b.0 - a.0).hypot(b.1 - a.1);
    let n = ((b.1 - a.1) / long * 0.22, -(b.0 - a.0) / long * 0.22);
    let look = paint(Skin::RUBBLE, [190, 184, 172]);
    let tall = 0.72;
    let v3 = |p: At, s: f64, y: f64| [p.0 + n.0 * s, y, p.1 + n.1 * s];
    let u = (a.0 + a.1).abs() % 3. / 3.;
    for s in [1., -1.] {
        let (p, q, yp, yq) = if s > 0. { (a, b, ya, yb) } else { (b, a, yb, ya) };
        // Out of the ground and a little narrower at the top. Seen from the side that `n` points to, a lies on the right.
        let c = [v3(q, s, yq - 0.5), v3(p, s, yp - 0.5), v3(p, s * 0.75, yp + tall), v3(q, s * 0.75, yq + tall)];
        m.quad_open(c, [u, (tall + 0.5) / 3., u + long / 3., 0.], look, [0.5, 0.95]);
        m.quad([v3(p, s, yp - 0.5), v3(p, -s, yp - 0.5), v3(p, -s * 0.75, yp + tall), v3(p, s * 0.75, yp + tall)], [0., 0.4, 0.15, 0.], look);
    }
    m.quad([v3(a, -0.75, ya + tall), v3(b, -0.75, yb + tall), v3(b, 0.75, yb + tall), v3(a, 0.75, ya + tall)], [0., 0.12, long / 3., 0.], paint(Skin::RUBBLE, [212, 206, 194]));
}

/// A pole for electricity with its wires to the next one, and with a lamp in towns.
pub fn pole(p: &Post, corner: [f64; 2], number: u8, finish: Finish, m: &mut MeshMaker) {
    if p.kind == PostKind::Metro {
        return;
    }
    m.begin(p.x - corner[0], p.y, p.z - corner[1], p.hx, p.hz, number);
    let near = finish == Finish::Near;
    let steel = if p.steel { paint(Skin::METAL, [142, 146, 146]).gloss(0.3) } else { paint(Skin::CONCRETE, [196, 192, 184]) };
    if near {
        m.lathe([0., -0.6, 0.], &[[0.11, 0.], [0.07, p.tall + 0.6]], 6, steel);
    } else {
        m.cube([0., p.tall / 2., 0.], [0.16, p.tall, 0.16], steel, WALLS);
    }
    let dark = paint(Skin::METAL, [74, 72, 70]);
    m.cube([0., p.tall - 0.35, 0.], [1.7, 0.09, 0.08], dark, ALL);
    if p.lit {
        let s = f64::from(p.to_road);
        m.beam([0., p.tall - 1.3, 0.], [s * 1.3, p.tall - 0.85, 0.], 0.05, 0.05, dark, false);
        m.cube([s * 1.5, p.tall - 0.84, 0.], [0.62, 0.08, 0.2], dark, OPEN);
        m.glow = Glow::Dusk;
        m.cube([s * 1.5, p.tall - 0.885, 0.], [0.56, 0.02, 0.16], paint(Skin::METAL, [255, 214, 150]), U);
        m.glow = Glow::None;
    }
    if !near {
        return;
    }
    for x in [-0.75, 0., 0.75] {
        m.lathe([x, p.tall - 0.3, 0.], &[[0.03, 0.], [0.06, 0.05], [0.03, 0.1], [0.05, 0.14]], 5, paint(Skin::METAL, [206, 200, 190]).gloss(0.6));
    }
    if let Some(n) = p.next {
        // The far end in the axes of this pole.
        let (dx, dz) = (n.x - p.x, n.z - p.z);
        for x in [-0.75, 0., 0.75] {
            let to = (dx + n.hz * x, dz - n.hx * x);
            let end = [to.0 * p.hz - to.1 * p.hx, n.y - p.y + n.tall - 0.16, to.0 * p.hx + to.1 * p.hz];
            let start = [x, p.tall - 0.16, 0.];
            let sag = 0.35 + (dx.hypot(dz) * 0.016) + x * 0.06;
            let at = |t: f64| [start[0] + (end[0] - start[0]) * t, start[1] + (end[1] - start[1]) * t - sag * 4. * t * (1. - t), start[2] + (end[2] - start[2]) * t];
            const PARTS: usize = 7;
            for k in 0..PARTS {
                m.beam(at(k as f64 / PARTS as f64), at((k + 1) as f64 / PARTS as f64), 0.022, 0.022, paint(Skin::METAL, [34, 34, 36]), false);
            }
        }
    }
}
