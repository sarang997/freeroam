//! Birds, built from a few rings and feathers. A mesh is as large as half its wing span is one, with the beak toward +Z.
//!
//! Every corner knows two places, and the shader moves it between them: wings open and folded, legs down and tucked away,
//! head up and pecking. The second place is packed into `material`, ten bits a coordinate, and the fourth byte of the
//! normal says which part it belongs to.
use crate::{Mesh, Vertex};
use std::f32::consts::{PI, TAU};

type V = [f32; 3];
type Rgb = [u8; 3];

pub const BIRDS: usize = 8;
/// The farthest that the second place can be, in half spans.
const ALT: f32 = 1.6;

const BODY: i8 = 0;
const WING: i8 = 1;
const HEAD: i8 = 2;
const LEG: i8 = 3;
const TAIL: i8 = 4;

/// Measures in metres, and colours.
pub struct BirdLook {
    pub span: f32,
    /// Half the length and thickness of the body.
    body: [f32; 2],
    head: f32,
    bill: [f32; 2],
    /// Length of the tail, and its half width closed and spread. A forked one is shorter in the middle.
    tail: [f32; 3],
    fork: f32,
    legs: f32,
    /// Depth of the wing at the shoulder, how far the tip points back, how narrow it ends, and the free feathers there.
    wing: [f32; 3],
    fingers: usize,
    back: Rgb,
    belly: Rgb,
    crown: Rgb,
    flight: Rgb,
    beak: Rgb,
    shins: Rgb,
    /// How far the body leans up while it stands, in radians.
    pub stance: f32,
    /// How high the wings are held in a glide, and how much paler they are from below.
    pub raised: f32,
    pub under: f32,
    /// A long neck that is folded in flight.
    pub neck: bool,
}

/// Sparrow, pigeon, parakeet, crow, chough, kite, vulture and egret.
pub static BIRD_LOOKS: [BirdLook; BIRDS] = [
    BirdLook { span: 0.25, body: [0.045, 0.026], head: 0.0185, bill: [0.014, 0.006], tail: [0.052, 0.011, 0.024], fork: 0.12, legs: 0.02, wing: [0.056, 0.025, 0.3], fingers: 0, back: [126, 88, 58], belly: [196, 184, 166], crown: [122, 92, 72], flight: [84, 62, 46], beak: [52, 46, 42], shins: [150, 116, 96], stance: 0.6, raised: 0.05, under: 0.35, neck: false },
    BirdLook { span: 0.66, body: [0.105, 0.056], head: 0.027, bill: [0.022, 0.006], tail: [0.12, 0.03, 0.085], fork: 0., legs: 0.035, wing: [0.135, 0.09, 0.25], fingers: 0, back: [138, 146, 160], belly: [122, 128, 146], crown: [74, 88, 98], flight: [98, 106, 120], beak: [56, 52, 52], shins: [186, 74, 66], stance: 0.42, raised: 0.1, under: 0.6, neck: false },
    BirdLook { span: 0.48, body: [0.08, 0.034], head: 0.024, bill: [0.018, 0.012], tail: [0.24, 0.012, 0.03], fork: -0.6, legs: 0.014, wing: [0.082, 0.075, 0.16], fingers: 0, back: [92, 164, 58], belly: [152, 196, 92], crown: [112, 178, 80], flight: [54, 124, 62], beak: [196, 42, 36], shins: [130, 126, 112], stance: 0.8, raised: 0.02, under: 0.1, neck: false },
    BirdLook { span: 0.95, body: [0.125, 0.062], head: 0.036, bill: [0.052, 0.012], tail: [0.17, 0.035, 0.11], fork: -0.12, legs: 0.075, wing: [0.185, 0.07, 0.6], fingers: 5, back: [34, 34, 38], belly: [66, 62, 62], crown: [28, 28, 32], flight: [26, 26, 31], beak: [24, 24, 26], shins: [30, 30, 32], stance: 0.36, raised: 0.08, under: 0.06, neck: false },
    BirdLook { span: 0.8, body: [0.11, 0.053], head: 0.03, bill: [0.03, 0.008], tail: [0.15, 0.032, 0.095], fork: -0.05, legs: 0.06, wing: [0.17, 0.06, 0.62], fingers: 5, back: [24, 24, 29], belly: [27, 27, 31], crown: [22, 22, 27], flight: [20, 20, 25], beak: [226, 186, 60], shins: [204, 72, 44], stance: 0.34, raised: 0.08, under: 0.04, neck: false },
    BirdLook { span: 1.5, body: [0.17, 0.07], head: 0.04, bill: [0.032, 0.012], tail: [0.27, 0.06, 0.15], fork: 0.3, legs: 0.05, wing: [0.25, 0.16, 0.55], fingers: 6, back: [104, 78, 56], belly: [128, 98, 70], crown: [142, 116, 90], flight: [62, 48, 38], beak: [44, 42, 42], shins: [176, 154, 80], stance: 0.75, raised: 0.03, under: 0.16, neck: false },
    BirdLook { span: 2.7, body: [0.34, 0.15], head: 0.055, bill: [0.055, 0.02], tail: [0.27, 0.1, 0.24], fork: -0.1, legs: 0.12, wing: [0.56, 0.12, 0.72], fingers: 7, back: [186, 158, 122], belly: [204, 180, 146], crown: [226, 216, 200], flight: [58, 47, 40], beak: [136, 130, 112], shins: [132, 124, 112], stance: 0.7, raised: 0.16, under: 0.2, neck: false },
    BirdLook { span: 0.92, body: [0.13, 0.055], head: 0.025, bill: [0.07, 0.007], tail: [0.08, 0.03, 0.075], fork: 0., legs: 0.17, wing: [0.2, 0.08, 0.5], fingers: 0, back: [240, 240, 234], belly: [244, 244, 240], crown: [242, 240, 230], flight: [236, 236, 232], beak: [214, 176, 62], shins: [54, 54, 46], stance: 0.5, raised: 0.05, under: 0., neck: true },
];

impl BirdLook {
    /// How high its middle is above its feet, in metres.
    pub fn height(&self) -> f32 {
        self.legs + self.body[1] * 0.8
    }
}

struct Maker<'a> {
    look: &'a BirdLook,
    mesh: Mesh,
    fine: bool,
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t.clamp(0., 1.)) as u8)
}

fn shade(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (f32::from(v) * k).min(255.) as u8)
}

/// Both sizes of one bird: with every feather, and for far away.
pub fn bird_meshes(look: usize) -> [Mesh; 2] {
    [true, false].map(|fine| {
        let mut m = Maker { look: &BIRD_LOOKS[look], mesh: Mesh::default(), fine };
        m.trunk();
        m.head();
        m.tail();
        for side in [1., -1.] {
            m.wing(side);
            if fine {
                m.leg(side);
            }
        }
        m.mesh
    })
}

impl Maker<'_> {
    /// One corner, in metres.
    fn corner(&mut self, at: V, alt: V, normal: V, uv: [f32; 2], colour: Rgb, open: f32, part: i8) -> u32 {
        let half = self.look.span / 2.;
        let packed = alt.iter().enumerate().fold(0u32, |sum, (i, v)| sum | (((v / half / ALT).clamp(-1., 1.) * 511.).round() as i32 as u32 & 1023) << (10 * i));
        let mut v = Vertex::new(at.map(|v| v / half), normal, uv, [colour[0], colour[1], colour[2], (open * 255.) as u8], packed);
        v.normal[3] = part;
        self.mesh.vertices.push(v);
        self.mesh.vertices.len() as u32 - 1
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.mesh.indices.extend([a, b, c, a, c, d]);
    }

    /// Rings along a line, each with its middle, half width and half height, from the back to the front.
    fn tube(&mut self, rings: &[(V, f32, f32)], part: i8, paint: impl Fn(usize, f32) -> Rgb, alt: impl Fn(V) -> V) {
        let sides = if self.fine { 10 } else { 5 };
        let mut last = 0;
        for (k, (middle, wide, tall)) in rings.iter().enumerate() {
            let (a, b) = (&rings[k.saturating_sub(1)], &rings[(k + 1).min(rings.len() - 1)]);
            let lean = (a.1 - b.1) / (b.0[2] - a.0[2]).hypot(b.0[1] - a.0[1]).max(1e-4);
            let first = self.mesh.vertices.len() as u32;
            for i in 0..=sides {
                let (s, c) = (i as f32 / sides as f32 * TAU).sin_cos();
                let at = add(*middle, [c * wide, s * tall, 0.]);
                let normal = [c / wide.max(1e-3), s / tall.max(1e-3), lean / wide.max(1e-3)];
                self.corner(at, alt(at), normal, [0.; 2], paint(k, s), 0.8 + 0.2 * s, part);
            }
            if k > 0 {
                for i in 0..sides {
                    self.quad(last + i, first + i, first + i + 1, last + i + 1);
                }
            }
            last = first;
        }
    }

    fn trunk(&mut self) {
        let l = self.look;
        let [long, r] = l.body;
        let rings: Vec<_> = BODY_RINGS.iter().map(|(z, k, y)| ([0., y * r, z * long], k * r, k * r * 0.95)).collect();
        // Folded, but still a neck: an egret's body ends without one.
        self.tube(&rings, BODY, |k, up| if k > 4 { blend(l.belly, l.crown, 0.5 + up) } else { blend(l.belly, l.back, up * 1.6 + 0.55) }, |p| p);
    }

    fn head(&mut self) {
        let l = self.look;
        let [long, r] = l.body;
        let h = l.head;
        let (from, neck): (V, V) = ([0., r * 0.35, long * 0.78], [0., r * 0.95 + h * 0.5, long * 1.12 + h * 0.7]);
        let paint = |k: usize, up: f32| match k {
            0 | 1 => blend(l.belly, l.crown, 0.6 + up * 0.6),
            2..=4 => blend(blend(l.belly, l.crown, 0.45), l.crown, up + 0.7),
            _ => l.beak,
        };
        let skull = |c: V, start: Vec<(V, f32, f32)>| {
            let mut rings = start;
            rings.extend([(add(c, [0., 0., -h * 0.35]), h * 0.93, h * 0.95), (add(c, [0., 0., h * 0.35]), h * 0.9, h * 0.88), (add(c, [0., -h * 0.12, h * 0.85]), h * 0.5, h * 0.5)]);
            let b = add(c, [0., -h * 0.15, h * 0.88]);
            rings.push((b, l.bill[1], l.bill[1] * 1.2));
            rings.push((add(b, [0., -l.bill[0] * 0.16, l.bill[0]]), l.bill[1] * 0.12, l.bill[1] * 0.12));
            rings
        };
        if l.neck {
            // Upright on the ground, and drawn back between the shoulders in the air.
            let c = [0., r * 4.4, long * 1.5];
            let rings = skull(c, vec![([0., r * 0.4, long * 0.75], r * 0.55, r * 0.6), ([0., r * 2.4, long * 1.42], r * 0.3, r * 0.42)]);
            let folded = [0., r * 0.75, long * 1.15];
            self.tube(&rings, HEAD, paint, |p| {
                let up = ((p[1] - r * 0.4) / (c[1] - r * 0.4)).clamp(0., 1.);
                if p[1] > c[1] - h * 1.5 { [p[0], p[1] - c[1] + folded[1], p[2] - c[2] + folded[2]] } else { [p[0] * 1.2, r * 0.2 + (p[1] - r * 2.4 * up) * 0.3, long * (0.75 + 0.3 * up)] }
            });
        } else {
            let rings = skull(neck, vec![(from, r * 0.66, r * 0.68), (add([0., (from[1] + neck[1]) / 2., (from[2] + neck[2]) / 2.], [0., 0., -h * 0.2]), h * 1.02, h * 1.1)]);
            // Down to the ground, about the root of the neck.
            let (s, c) = (-1.0f32).sin_cos();
            self.tube(&rings, HEAD, paint, |p| {
                let (y, z) = (p[1] - from[1], p[2] - from[2]);
                let k = (z / (neck[2] - from[2])).clamp(0., 1.);
                [p[0], p[1] + (from[1] + y * c + z * s - p[1]) * k, p[2] + (from[2] + z * c - y * s - p[2]) * k]
            });
        }
    }

    fn tail(&mut self) {
        let l = self.look;
        let [long, r] = l.body;
        let [far, narrow, wide] = l.tail;
        let parts = if self.fine { 6 } else { 2 };
        let y = r * 0.12;
        let tone = blend(l.flight, l.back, 0.4);
        for i in 0..parts {
            let row = |k: usize| k as f32 / parts as f32 * 2. - 1.;
            // The outermost feathers reach farthest in a forked tail, and the middle ones in a wedge.
            let end = |a: f32| -long * 0.75 - far * (1. - if l.fork > 0. { l.fork * (1. - a.abs()) } else { -l.fork * a.abs() });
            let (a, b) = (row(i), row(i + 1));
            let root = |a: f32| [a * narrow * 0.7, y, -long * 0.7];
            let tip = |a: f32, w: f32, lift: f32| [a * w, y - r * 0.15 - a.abs() * lift, end(a)];
            let (n, step) = ([0., 1., 0.], if i % 2 == 0 { 1. } else { 0.9 });
            let c = shade(tone, step);
            let corners = [(root(a), root(a), c), (root(b), root(b), c), (tip(b, narrow, r * 0.1), tip(b, wide, 0.), shade(c, 0.8)), (tip(a, narrow, r * 0.1), tip(a, wide, 0.), shade(c, 0.8))];
            let ids = corners.map(|(p, q, c)| self.corner(p, q, n, [0.; 2], c, 0.95, TAIL));
            self.quad(ids[0], ids[1], ids[2], ids[3]);
        }
    }

    /// Where a point of the open wing is, `s` along it and `c` from its front to its back edge.
    fn on_wing(&self, side: f32, s: f32, c: f32) -> V {
        let l = self.look;
        let [long, r] = l.body;
        let [deep, sweep, tip] = l.wing;
        let x = r * 0.55 + s * (l.span / 2. - r * 0.55);
        let front = deep * 0.22;
        let lead = if s < 0.42 { front * (s / 0.42 * PI / 2.).sin() } else { front - (front + sweep) * ((s - 0.42) / 0.58).powf(1.7) };
        let depth = deep * if s < 0.42 { 1. - 0.1 * s } else { 0.958 - (0.958 - tip * 0.7) * ((s - 0.42) / 0.58).powf(if tip > 0.45 { 2.2 } else { 1.25 }) };
        [side * x, r * 0.42 + depth * 0.1 * (c * PI).sin(), long * 0.5 + lead - depth * c]
    }

    /// The same point with the wing folded against the flank.
    fn on_flank(&self, side: f32, s: f32, c: f32) -> V {
        let l = self.look;
        let [long, r] = l.body;
        let reach = long * 1.25 + l.tail[0] * 0.42;
        let z = long * 0.62 - reach * (s * 0.82 + c * 0.18 * (1. - s));
        let round = ring_at(z / long) * r;
        let y = r * (0.12 + (c - 0.42) * 1.25 * (1. - s * 0.75));
        let x = (round * round - (y - r * 0.1).powi(2)).max(0.).sqrt().max(r * 0.2 * (1. - s) + r * 0.1);
        [side * (x + r * 0.07), y, z]
    }

    fn wing(&mut self, side: f32) {
        let l = self.look;
        let fingers = if self.fine { l.fingers } else { 0 };
        // Where the free feathers begin.
        let hand = if fingers > 0 { 0.74 } else { 1. };
        let rows: Vec<f32> = if self.fine { vec![0., 0.14, 0.28, 0.42, 0.56, 0.74, if hand > 0.88 { 0.88 } else { hand }, 1.] } else { vec![0., 0.42, 1.] };
        let rows: Vec<f32> = rows.into_iter().filter(|s| *s <= hand).collect();
        let across: &[f32] = if self.fine { &[0., 0.22, 0.45, 0.8, 1.] } else { &[0., 1.] };
        let tone = |s: f32, c: f32| {
            let base = blend(l.back, l.flight, (c - 0.3) * 2.6 + (s - 0.45) * 2.2);
            // Two bars across the wing of a rock pigeon.
            if l.span == 0.66 && c > 0.4 && c < 0.9 && s < 0.5 { shade(base, 0.42) } else { base }
        };
        let mut last = 0;
        for (k, s) in rows.iter().enumerate() {
            let first = self.mesh.vertices.len() as u32;
            for (j, c) in across.iter().enumerate() {
                // The back edge is made of feathers.
                let ragged = if j + 1 == across.len() && k % 2 == 1 { 0.93 } else { 1. };
                let (at, alt) = (self.on_wing(side, *s, c * ragged), self.on_flank(side, *s, *c));
                self.corner(at, alt, [0., 1., 0.], [*s, *c], tone(*s, *c), 0.95, WING);
            }
            if k > 0 {
                for j in 0..across.len() as u32 - 1 {
                    self.quad(last + j, first + j, first + j + 1, last + j + 1);
                }
            }
            last = first;
        }
        for n in 0..fingers {
            let at = |k: f32| k / fingers as f32;
            let (c0, c1) = (at(n as f32), at(n as f32 + 1.));
            let far = 1. - 0.13 * (c0 * 1.1).powi(2) - if n == 0 { 0.035 } else { 0. };
            let (a, b) = (self.on_wing(side, hand, c0), self.on_wing(side, hand, c1));
            // Each one points a little farther back than the one before.
            let half = l.span / 2.;
            let back = (c0 - 0.12) * l.wing[0] * 0.55 + l.wing[1] * 0.35;
            let (reach, mid) = (half * (far - hand), (a[2] + b[2]) / 2.);
            let slim = (a[2] - b[2]) * 0.36;
            let on = |t: f32, w: f32| [a[0] + side * reach * t, a[1] + reach * 0.16 * t * t, mid - back * t * t + w * slim];
            let points = [(a, hand, c0), (b, hand, c1), (on(0.6, 1.1), 0.9, c0), (on(0.6, -1.1), 0.9, c1), (on(1., 0.25), far, c0), (on(1., -0.35), far, c1)];
            let ids = points.map(|(p, s, c)| self.corner(p, self.on_flank(side, s, c), [0., 1., 0.], [s, c], tone(s, 0.8), 0.95, WING));
            self.quad(ids[0], ids[2], ids[3], ids[1]);
            self.quad(ids[2], ids[4], ids[5], ids[3]);
        }
    }

    fn leg(&mut self, side: f32) {
        let l = self.look;
        let [long, r] = l.body;
        let thick = (l.legs * 0.055).max(l.span * 0.004);
        let x = side * r * 0.42;
        let (top, foot) = (-r * 0.55, -l.height());
        // Long legs trail behind the tail, and short ones vanish among the feathers.
        let tuck = |y: f32| {
            let t = (top - y) / (top - foot);
            [x * 0.5, -r * 0.35, -long * 0.45 - t * l.legs * if l.neck { 1.5 } else { 0.4 }]
        };
        for [dx, dz] in [[thick, 0.], [0., thick]] {
            let ids = [(-1., top), (1., top), (1., foot), (-1., foot)].map(|(s, y)| {
                let t = tuck(y);
                self.corner([x + dx * s, y, dz * s], [t[0] + dx * s, t[1], t[2]], [side, 0.2, 0.3], [0.; 2], l.shins, 0.6, LEG)
            });
            self.quad(ids[0], ids[1], ids[2], ids[3]);
        }
        let toe = l.legs * 0.3 + r * 0.22;
        let t = tuck(foot);
        for angle in [-0.55f32, 0., 0.55, PI] {
            let (s, c) = angle.sin_cos();
            let ids = [[-c * thick, s * thick], [c * thick, -s * thick], [s * toe, c * toe]].map(|[px, pz]| self.corner([x + px, foot + thick * 0.6, pz], [t[0], t[1], t[2] - pz.abs() * 0.4], [0., 1., 0.], [0.; 2], l.shins, 0.6, LEG));
            self.mesh.indices.extend(ids);
        }
    }
}

/// Along the body from back to front: where, how thick, and how high its middle is.
const BODY_RINGS: [(f32, f32, f32); 7] = [(-1., 0.2, 0.15), (-0.7, 0.5, 0.08), (-0.3, 0.86, 0.), (0.1, 1., -0.02), (0.5, 0.93, 0.02), (0.82, 0.7, 0.2), (1.02, 0.4, 0.42)];

fn ring_at(z: f32) -> f32 {
    let k = BODY_RINGS.iter().rposition(|r| r.0 <= z).unwrap_or(0).min(BODY_RINGS.len() - 2);
    let (a, b) = (BODY_RINGS[k], BODY_RINGS[k + 1]);
    a.1 + (b.1 - a.1) * ((z - a.0) / (b.0 - a.0)).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birds_have_their_size_and_stay_small() {
        for (i, look) in BIRD_LOOKS.iter().enumerate() {
            let [near, far] = bird_meshes(i);
            for (mesh, most) in [(&near, 700), (&far, 150)] {
                let (lo, hi) = mesh.bounds();
                assert!((hi[0] - 1.).abs() < 0.06 && (lo[0] + 1.).abs() < 0.06, "{i}: {lo:?} {hi:?}");
                assert!(mesh.indices.len() / 3 < most, "{i}: {}", mesh.indices.len() / 3);
                assert!(mesh.vertices.iter().all(|v| v.position.iter().all(|p| p.is_finite() && p.abs() < ALT)));
                assert!(mesh.indices.iter().all(|k| (*k as usize) < mesh.vertices.len()));
            }
            // It stands on its feet.
            assert!((near.bounds().0[1] * look.span / 2. + look.height()).abs() < 0.01);
        }
    }
}
