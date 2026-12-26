//! A square of wall or roof as it is painted: colour, what it is made of, how high it stands out and how rough it is.
//! Everything repeats from edge to edge.
use std::f32::consts::TAU;

/// Texels along each side of a skin.
pub const SIDE: usize = 512;
const S: usize = SIDE;
/// Metres that a skin covers unless its owner says otherwise.
pub const METRES: f32 = 3.;
/// Millimetres of wall that one texel covers.
const TEXEL: f32 = METRES * 1000. / S as f32;

pub type Tone = [f32; 3];

/// Painted wall, fittings that keep their own colour, and glass. They are in the fourth channel of a skin.
pub const WALL: f32 = 1.;
pub const FITTING: f32 = 0.5;
pub const GLASS: f32 = 0.;

pub const fn tone(hex: u32) -> Tone {
    [((hex >> 16) & 255) as f32 / 255., ((hex >> 8) & 255) as f32 / 255., (hex & 255) as f32 / 255.]
}
pub fn grey(v: f32) -> Tone {
    [v; 3]
}
pub fn mix(a: Tone, b: Tone, t: f32) -> Tone {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}
pub fn dim(a: Tone, k: f32) -> Tone {
    a.map(|v| v * k)
}
pub fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// One spot of a sheet.
#[derive(Clone, Copy, Debug)]
pub struct Dot {
    pub tone: Tone,
    pub kind: f32,
    /// Millimetres that it stands out of the wall.
    pub high: f32,
    pub rough: f32,
    /// How much of the sky a hidden corner still sees, besides what follows from the heights around it.
    pub shade: f32,
}

pub struct Sheet {
    pub dots: Vec<Dot>,
    seed: u32,
}

/// Millimetres and texels are both small numbers. Rectangles are in texels, from the upper left corner.
#[derive(Clone, Copy, Debug)]
pub struct Area(pub f32, pub f32, pub f32, pub f32);

/// What a part is made of.
#[derive(Clone, Copy, Debug)]
pub struct Stuff {
    pub tone: Tone,
    pub kind: f32,
    pub high: f32,
    pub rough: f32,
}

pub const fn stuff(hex: u32, kind: f32, high: f32, rough: f32) -> Stuff {
    Stuff { tone: tone(hex), kind, high, rough }
}

impl Sheet {
    pub fn new(seed: u32, base: Stuff) -> Self {
        let Stuff { tone, kind, high, rough } = base;
        Self { dots: vec![Dot { tone, kind, high, rough, shade: 1. }; S * S], seed: seed.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995 }
    }

    pub fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut h = self.seed;
        h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
        ((h ^ (h >> 13)) >> 8) as f32 / (1 << 24) as f32
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.random()
    }

    /// Runs over every spot. `f` gets the column, the row and the spot.
    pub fn each(&mut self, mut f: impl FnMut(usize, usize, &mut Dot)) {
        for (k, d) in self.dots.iter_mut().enumerate() {
            f(k % S, k / S, d);
        }
    }

    /// Runs over the spots of a rectangle, around the edges of the sheet too. `f` gets the distance in texels from the
    /// left and upper edge, and the spot.
    pub fn within(&mut self, Area(x, y, w, h): Area, mut f: impl FnMut(f32, f32, &mut Dot)) {
        for row in y.round() as i32..(y + h).round() as i32 {
            for col in x.round() as i32..(x + w).round() as i32 {
                let k = row.rem_euclid(S as i32) as usize * S + col.rem_euclid(S as i32) as usize;
                f(col as f32 + 0.5 - x, row as f32 + 0.5 - y, &mut self.dots[k]);
            }
        }
    }

    pub fn put(&mut self, area: Area, s: Stuff) {
        self.within(area, |_, _, d| (d.tone, d.kind, d.high, d.rough) = (s.tone, s.kind, s.high, s.rough));
    }

    /// A part whose edges are rounded over `soft` texels, with a little grain in its colour.
    pub fn part(&mut self, area: Area, s: Stuff, soft: f32, grain: f32) {
        let mut seed = self.seed;
        self.within(area, |x, y, d| {
            let edge = x.min(y).min(area.2 - x).min(area.3 - y);
            let round = (1. - (edge / soft).min(1.)).powi(2);
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 24) as f32 / 255. - 0.5;
            d.tone = dim(s.tone, 1. + n * grain);
            (d.kind, d.rough) = (s.kind, s.rough);
            d.high = s.high - round * soft * TEXEL * 0.5;
        });
        self.seed = seed;
    }

    /// Darkens what lies below a ledge.
    pub fn shade_under(&mut self, area: Area, strength: f32) {
        self.within(area, |_, y, d| {
            let k = 1. - strength * (1. - y / area.3);
            d.shade *= k;
            d.tone = dim(d.tone, 0.5 + 0.5 * k);
        });
    }

    /// Dark streaks that rain leaves below ledges.
    pub fn streaks(&mut self, x0: f32, x1: f32, y: f32, count: usize, long: f32, strength: f32) {
        for _ in 0..count {
            let (x, l, w) = (self.between(x0, x1), long * self.between(0.3, 1.), self.between(2., 7.));
            let k = strength * self.between(0.4, 1.);
            self.within(Area(x, y, w, l), |dx, dy, d| {
                let across = 1. - ((dx / w) * 2. - 1.).powi(2);
                let t = k * across * (1. - dy / l).powf(1.3) * step(0., 6., dy);
                d.tone = mix(d.tone, tone(0x3a342a), t);
                d.rough += (0.95 - d.rough) * t * 0.5;
            });
        }
    }

    /// Grain that no part of a building is without: tiny changes of colour and height.
    pub fn grit(&mut self, colour: f32, high: f32) {
        let mut seed = self.seed;
        for d in &mut self.dots {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 24) as f32 / 255. - 0.5;
            d.tone = dim(d.tone, 1. + n * colour);
            d.high += n * high;
        }
        self.seed = seed;
    }

    /// Colour with what the place is made of, and the direction, roughness and openness of the surface.
    ///
    /// The second picture holds, from 0 to 255: how far the surface leans toward growing u and toward growing v (128 is
    /// not at all), its roughness, and how much light reaches it.
    pub fn done(&self) -> (Vec<u8>, Vec<u8>) {
        let high: Vec<f32> = self.dots.iter().map(|d| d.high).collect();
        let (near, wide) = (blur(&high, 5), blur(&high, 22));
        let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
        let mut colour = Vec::with_capacity(S * S * 4);
        let mut surface = Vec::with_capacity(S * S * 4);
        for (k, d) in self.dots.iter().enumerate() {
            colour.extend([byte(d.tone[0]), byte(d.tone[1]), byte(d.tone[2]), byte(d.kind)]);
            let (x, y) = (k % S, k / S);
            let at = |dx: usize, dy: usize| high[(y + dy) % S * S + (x + dx) % S];
            // One step to each side.
            let (du, dv) = ((at(1, 0) - at(S - 1, 0)) / (2. * TEXEL), (at(0, 1) - at(0, S - 1)) / (2. * TEXEL));
            let l = (du * du + dv * dv + 1.).sqrt();
            // Hollows see less of the sky than whatever stands around them.
            let deep = ((near[k] - d.high) / 26.).max(0.) + ((wide[k] - d.high) / 90.).max(0.);
            surface.extend([byte(0.5 - du / l * 0.5), byte(0.5 - dv / l * 0.5), byte(d.rough), byte(d.shade / (1. + deep * 1.6))]);
        }
        (colour, surface)
    }
}

/// Mean of a square of texels, around the edges too.
fn blur(from: &[f32], reach: usize) -> Vec<f32> {
    let run = |from: &[f32]| {
        // Along rows, and turned over so that the second run goes along columns.
        let mut out = vec![0.; S * S];
        for y in 0..S {
            let row = &from[y * S..(y + 1) * S];
            let mut sum: f32 = (0..=reach * 2).map(|x| row[(x + S - reach) % S]).sum();
            for x in 0..S {
                out[x * S + y] = sum / (reach * 2 + 1) as f32;
                sum += row[(x + reach + 1) % S] - row[(x + S - reach) % S];
            }
        }
        out
    };
    run(&run(from))
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(0x27d4_eb2d) ^ y.wrapping_mul(0x1656_67b1) ^ seed.wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / (1 << 24) as f32
}

/// Soft noise around zero, from -0.5 to 0.5, with so many bumps along each side of the sheet and finer ones on top.
pub fn clouds(across: u32, down: u32, octaves: u32, seed: u32) -> Vec<f32> {
    let mut out = vec![0.; S * S];
    let (mut strength, mut whole) = (1., 0.);
    for o in 0..octaves {
        let (nx, ny) = ((across << o).min(S as u32), (down << o).min(S as u32));
        // Weights along a row are the same for every row.
        let columns: Vec<(usize, usize, f32)> = (0..S)
            .map(|x| {
                let t = x as f32 * nx as f32 / S as f32;
                let f = t.fract();
                (t as usize, (t as usize + 1) % nx as usize, f * f * (3. - 2. * f))
            })
            .collect();
        let line = |j: u32| -> Vec<f32> { (0..nx).map(|i| hash(i, j % ny, seed + o * 17) - 0.5).collect() };
        let mut now = (u32::MAX, vec![], vec![]);
        for y in 0..S {
            let t = y as f32 * ny as f32 / S as f32;
            let (j, f) = (t as u32, t.fract());
            if now.0 != j {
                now = (j, line(j), line(j + 1));
            }
            let f = f * f * (3. - 2. * f);
            for (d, &(a, b, u)) in out[y * S..(y + 1) * S].iter_mut().zip(&columns) {
                let (p, q) = (now.1[a] + (now.1[b] - now.1[a]) * u, now.2[a] + (now.2[b] - now.2[a]) * u);
                *d += (p + (q - p) * f) * strength;
            }
        }
        whole += strength;
        strength *= 0.55;
    }
    for v in &mut out {
        *v /= whole * 0.75;
    }
    out
}

/// Which stone a spot belongs to, how far it is from the joint beside it in cells, and from the middle of its stone.
#[derive(Clone, Copy)]
pub struct Stone {
    pub id: u32,
    pub joint: f32,
    pub middle: f32,
}

/// Stones that fit together, as in a wall of rubble.
pub fn stones(across: i32, down: i32, wild: f32, seed: u32) -> Vec<Stone> {
    let point = |i: i32, j: i32| {
        let (a, b) = (i.rem_euclid(across) as u32, j.rem_euclid(down) as u32);
        // Rows are set off against each other, as masons do.
        let shift = if j.rem_euclid(2) == 1 { 0.5 } else { 0. };
        [i as f32 + shift + 0.5 + (hash(a, b, seed) - 0.5) * wild, j as f32 + 0.5 + (hash(a, b, seed + 1) - 0.5) * wild * 0.7]
    };
    let mut out = Vec::with_capacity(S * S);
    for y in 0..S {
        for x in 0..S {
            let p = [x as f32 * across as f32 / S as f32, y as f32 * down as f32 / S as f32];
            let (i, j) = (p[0] as i32, p[1] as i32);
            let (mut best, mut least, mut at) = (0, 9e9, [0.; 2]);
            let mut near = [([0.; 2], 0_u32); 25];
            for (k, n) in near.iter_mut().enumerate() {
                let (a, b) = (i + k as i32 % 5 - 2, j + k as i32 / 5 - 2);
                let q = point(a, b);
                *n = (q, (b.rem_euclid(down) * across + a.rem_euclid(across)) as u32);
                let d = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
                if d < least {
                    (best, least, at) = (k, d, q);
                }
            }
            // Distance to the line halfway to each neighbour.
            let mut joint = 9e9_f32;
            for (k, (q, _)) in near.iter().enumerate() {
                if k == best {
                    continue;
                }
                let d = [q[0] - at[0], q[1] - at[1]];
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-4);
                let middle = [(q[0] + at[0]) / 2. - p[0], (q[1] + at[1]) / 2. - p[1]];
                joint = joint.min((middle[0] * d[0] + middle[1] * d[1]) / l);
            }
            out.push(Stone { id: near[best].1, joint: joint.max(0.), middle: least.sqrt() });
        }
    }
    out
}

/// A number from 0 to 1 that belongs to a stone, a board or a brick.
pub fn luck(id: u32, salt: u32) -> f32 {
    hash(id, salt, 977)
}

/// A wave that starts over at every edge of the sheet, from -1 to 1.
pub fn wave(at: usize, times: f32) -> f32 {
    (at as f32 / S as f32 * times * TAU).sin()
}
