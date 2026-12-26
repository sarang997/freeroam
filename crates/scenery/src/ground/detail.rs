//! What the ground is made of when seen from close by. Every material is a square that repeats: its colour, its relief,
//! how rough it is and how much sky reaches its hollows.
//!
//! The original had five grey patterns. Here each kind of ground has a colour and a relief of its own, in metres, so that
//! the renderer can let materials meet along their relief and light them properly. Rock, river stones and meadow start
//! from scans, and the rest is laid stone by stone and blade by blade.
use super::canvas::{blend, blurred, cells, hash, integrate, mix, noise, octaves, ridges, scale, step, turn_of, Canvas, Plane, Rgb, Stone};
use rayon::prelude::*;

/// Texels along one side of every layer.
pub const DETAIL_SIZE: usize = 1024;
pub const DETAIL_LAYERS: usize = 15;
/// Metres after which positions in the renderer start again.
pub const WRAP: f32 = 4096.;

/// Order of the layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Detail {
    /// Stone chips in fresh bitumen.
    TarmacNew = 0,
    /// Grey with age, worn down to its stones and broken into a net of cracks.
    TarmacCracked = 1,
    /// Mended again and again, with cracks sealed in black.
    TarmacPatched = 2,
    /// Crushed stone trodden into dust: verges and rough roads.
    Gravel = 3,
    /// Packed earth.
    Dirt = 4,
    /// Short turf.
    Grass = 5,
    /// Needles, twigs and cones.
    ForestFloor = 6,
    /// Beds of rock seen from the side. They run along the rows of the picture.
    Strata = 7,
    /// Slabs of rock seen from above, with rubble between them.
    Crag = 8,
    /// Loose angular rock on steep slopes.
    Scree = 9,
    Snow = 10,
    Mud = 11,
    /// What a river leaves on its banks.
    RiverStones = 12,
    Sand = 13,
    /// A pasture from some way off, to stand in for turf where that would show its pattern.
    Meadow = 14,
}

impl Detail {
    pub const ALL: [Self; DETAIL_LAYERS] = [
        Self::TarmacNew, Self::TarmacCracked, Self::TarmacPatched, Self::Gravel, Self::Dirt, Self::Grass, Self::ForestFloor, Self::Strata, Self::Crag,
        Self::Scree, Self::Snow, Self::Mud, Self::RiverStones, Self::Sand, Self::Meadow,
    ];

    /// How many times the picture repeats in `WRAP` metres. The renderer counts positions from a corner that jumps by that
    /// much, and patterns must not jump with it.
    pub const fn repeats(self) -> u32 {
        match self {
            Self::TarmacNew | Self::Sand => 1365,
            Self::TarmacCracked | Self::Dirt | Self::Mud => 1024,
            Self::TarmacPatched | Self::Scree => 819,
            Self::Gravel | Self::ForestFloor | Self::Grass => 1638,
            Self::Strata | Self::Snow => 683,
            Self::Crag | Self::Meadow => 293,
            Self::RiverStones => 1170,
        }
    }

    /// Metres after which the picture repeats.
    pub const fn metres(self) -> f32 {
        WRAP / self.repeats() as f32
    }
}

/// One material, four bytes a texel in both pictures.
pub struct DetailLayer {
    /// Colour in sRGB, and height from 0 to 1 over `relief` metres.
    pub look: Vec<u8>,
    /// Slope toward +X and +Z as the normal's share, 0.5 being level. Then roughness, and open sky from 0 to 1.
    pub feel: Vec<u8>,
    /// Metres between the lowest and the highest texel.
    pub relief: f32,
    /// Average colour, linear. The land is painted in broad strokes, and `look / mean` breaks that up.
    pub mean: Rgb,
    /// Average roughness.
    pub rough: f32,
}

pub struct DetailSet {
    pub size: usize,
    pub layers: Vec<DetailLayer>,
}

/// Makes every material. This takes a while, so it is spread over all threads.
pub fn bake_detail(size: usize) -> DetailSet {
    DetailSet { size, layers: Detail::ALL.into_par_iter().map(|d| bake_layer(d, size)).collect() }
}

pub fn bake_layer(detail: Detail, size: usize) -> DetailLayer {
    let canvas = Canvas::new(size, detail.metres());
    match detail {
        Detail::TarmacNew => finish(tarmac_new(canvas), 1.1),
        Detail::TarmacCracked => finish(tarmac_cracked(canvas), 1.2),
        Detail::TarmacPatched => finish(tarmac_patched(canvas), 1.1),
        Detail::Gravel => finish(gravel(canvas), 1.4),
        Detail::Dirt => finish(dirt(canvas), 1.3),
        Detail::Grass => finish(grass(canvas), 0.75),
        Detail::ForestFloor => finish(forest_floor(canvas), 0.8),
        Detail::Strata => strata(canvas),
        Detail::Crag => crag(canvas),
        Detail::Scree => finish(scree(canvas), 1.6),
        Detail::Snow => finish(snow(canvas), 1.0),
        Detail::Mud => finish(mud(canvas), 1.2),
        Detail::RiverStones => river_stones(canvas),
        Detail::Sand => finish(sand(canvas), 1.0),
        Detail::Meadow => meadow(canvas),
    }
}

pub fn to_srgb(v: f32) -> u8 {
    let v = v.clamp(0., 1.);
    let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 };
    (c * 255. + 0.5) as u8
}

pub fn to_linear(v: u8) -> f32 {
    let c = v as f32 / 255.;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// sRGB as it would be written in a paint program.
const fn hex(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}
fn rgb(v: u32) -> Rgb {
    hex(v).map(to_linear)
}

/// Normals from heights. No slope comes out steeper than `most`, because a single texel cannot show an edge anyway.
fn normals_of(c: &Canvas, most: f32) -> Vec<[f32; 2]> {
    let n = c.n;
    (0..n * n)
        .map(|k| {
            let (x, y) = (k % n, k / n);
            let a = (c.height[y * n + (x + n - 1) % n] - c.height[y * n + (x + 1) % n]) / (2. * c.texel);
            let b = (c.height[(y + n - 1) % n * n + x] - c.height[(y + 1) % n * n + x]) / (2. * c.texel);
            let soft = 1. / (1. + (a * a + b * b) / (most * most)).sqrt();
            let (a, b) = (a * soft, b * soft);
            let l = (1. + a * a + b * b).sqrt();
            [a / l, b / l]
        })
        .collect()
}

fn finish(c: Canvas, most: f32) -> DetailLayer {
    let (normals, open) = (normals_of(&c, most), c.open());
    packed(c, &normals, &open)
}

/// Turns a canvas into pictures.
fn packed(c: Canvas, normals: &[[f32; 2]], open: &[f32]) -> DetailLayer {
    let n = c.n;
    // A few texels may stick out further, and are cut off so that the others keep their precision.
    let mut sorted: Vec<f32> = c.height.iter().step_by(7).copied().collect();
    sorted.sort_unstable_by(f32::total_cmp);
    let (low, high) = (sorted[sorted.len() / 500], sorted[sorted.len() - 1 - sorted.len() / 500]);
    let relief = (high - low).max(1e-4);
    let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let mut look = Vec::with_capacity(n * n * 4);
    let mut feel = Vec::with_capacity(n * n * 4);
    let mut mean = [0f64; 3];
    let mut rough = 0f64;
    for k in 0..n * n {
        // Dirt gathers wherever little sky is seen.
        let colour = scale(c.albedo[k], 0.72 + 0.28 * open[k]);
        look.extend([to_srgb(colour[0]), to_srgb(colour[1]), to_srgb(colour[2]), byte((c.height[k] - low) / relief)]);
        feel.extend([byte(normals[k][0] * 0.5 + 0.5), byte(normals[k][1] * 0.5 + 0.5), byte(c.rough[k]), byte(open[k])]);
        mean.iter_mut().zip(colour).for_each(|(m, v)| *m += v as f64);
        rough += c.rough[k] as f64;
    }
    let all = 1. / (n * n) as f64;
    DetailLayer { look, feel, relief, mean: mean.map(|m| (m * all) as f32), rough: (rough * all) as f32 }
}

/// Scatters stones until they have covered `cover` of the canvas `over` times. Large ones come first.
struct Scatter {
    seed: i32,
    least: f32,
    most: f32,
    /// How much rarer large stones are than small ones.
    bias: f32,
    cover: f32,
    tall: (f32, f32),
    sharp: (f32, f32),
    rough: (f32, f32),
    /// How many times its own size a stone may roll before it lies still.
    rolls: usize,
}

impl Scatter {
    fn lay(&self, c: &mut Canvas, tint: impl Fn(i32, f32) -> Rgb, room: impl Fn(usize, f32) -> bool) {
        let side = c.metres();
        let mut sizes = vec![];
        let mut covered = 0.;
        let wanted = side * side * self.cover;
        while covered < wanted {
            let i = sizes.len() as i32;
            let r = self.least + (self.most - self.least) * hash(i, 1, self.seed).powf(self.bias);
            covered += r * r * 2.6;
            sizes.push((r, i));
        }
        sizes.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for (r, i) in sizes {
            let h = |k: i32| hash(i, k, self.seed);
            let (x, y) = (h(2) * side, h(3) * side);
            // Whatever falls on top of another stone rolls down into the nearest gap.
            let (mut x, mut y) = (x, y);
            let level = |x: f32, y: f32| c.height[(y.rem_euclid(side) / c.texel) as usize % c.n * c.n + (x.rem_euclid(side) / c.texel) as usize % c.n];
            for _ in 0..self.rolls {
                let next = (0..6).map(|q| (x + (q as f32 * 1.0472).cos() * r * 1.3, y + (q as f32 * 1.0472).sin() * r * 1.3)).min_by(|a, b| level(a.0, a.1).total_cmp(&level(b.0, b.1))).unwrap();
                if level(next.0, next.1) >= level(x, y) - r * 0.12 {
                    break;
                }
                (x, y) = next;
            }
            let at = (y.rem_euclid(side) / c.texel) as usize % c.n * c.n + (x.rem_euclid(side) / c.texel) as usize % c.n;
            if !room(at, r) {
                continue;
            }
            let pick = |(a, b): (f32, f32), k: i32| mix(a, b, h(k));
            c.put(&Stone { x, y, radius: r, tall: pick(self.tall, 4), sharp: pick(self.sharp, 5), tint: tint(i, r), rough: pick(self.rough, 6), seed: self.seed * 131 + i });
        }
    }
}

const ALWAYS: fn(usize, f32) -> bool = |_, _| true;

/// Chips of the hill that the road was cut through, mostly grey.
fn chip(i: i32, seed: i32, light: f32) -> Rgb {
    let (r, t) = (hash(i, 20, seed), hash(i, 21, seed));
    let stone = if r < 0.55 { rgb(0x7d7b78) } else if r < 0.75 { rgb(0x928a7e) } else if r < 0.9 { rgb(0x63666a) } else { rgb(0xb0aba2) };
    scale(stone, light * (0.75 + t * 0.5))
}

fn tarmac_new(mut c: Canvas) -> Canvas {
    let n = c.n;
    let broad = octaves(n, 3, 4, 0.55, 1010);
    let grit = octaves(n, 128, 2, 0.6, 1020);
    c.each(|k, h, a, r| {
        *h = grit[k] * 0.0005 + broad[k] * 0.0006;
        *a = scale(rgb(0x3b3b3d), 1. + grit[k] * 0.3 + broad[k] * 0.12);
        *r = 0.8 + grit[k] * 0.08;
    });
    Scatter { seed: 1001, least: 0.0024, most: 0.0085, bias: 1.5, cover: 1.15, tall: (0.32, 0.6), sharp: (0.35, 0.95), rough: (0.62, 0.85), rolls: 0 }.lay(&mut c, |i, _| blend(chip(i, 1002, 0.62), rgb(0x3b3b3d), hash(i, 9, 1003) * 0.8), ALWAYS);
    // Rollers press everything level.
    c.each(|_, h, _, _| *h = h.min(0.0016 + (*h - 0.0016) * 0.35));
    c
}

/// Cracks as wide as they are given in metres, 1 in the middle and 0 outside.
fn crack(edge: f32, cell: f32, wide: f32) -> f32 {
    1. - step(wide * 0.35, wide, edge * cell)
}

fn tarmac_cracked(mut c: Canvas) -> Canvas {
    let n = c.n;
    let side = c.metres();
    let broad = octaves(n, 3, 4, 0.55, 1110);
    let grit = octaves(n, 128, 2, 0.6, 1120);
    let bend = octaves(n, 11, 4, 0.42, 1130);
    let net = cells(n, 36, 1140, &bend, 0.6);
    let plates = cells(n, 11, 1150, &bend, 0.35);
    let slabs = cells(n, 2, 1160, &bend, 0.12);
    let tired = octaves(n, 3, 3, 0.5, 1170);
    c.each(|k, h, a, r| {
        *h = grit[k] * 0.0006 + broad[k] * 0.0012;
        *a = scale(blend(rgb(0x5f5d5a), rgb(0x757068), step(-0.4, 0.5, broad[k])), 1. + grit[k] * 0.22);
        *r = 0.88;
    });
    Scatter { seed: 1101, least: 0.0024, most: 0.009, bias: 1.4, cover: 1.5, tall: (0.4, 0.75), sharp: (0.3, 0.9), rough: (0.72, 0.92), rolls: 0 }.lay(&mut c, |i, _| blend(chip(i, 1102, 1.0), rgb(0x6a6762), 0.35), ALWAYS);
    let dust = rgb(0x857b6c);
    c.each(|k, h, a, r| {
        // Where the ground beneath is soft the net closes up, and pieces have come out.
        let weak = step(0.08, 0.42, tired[k]);
        let split = (crack(net[k].0, side / 36., 0.0065) * weak).max(crack(plates[k].0, side / 11., 0.0075) * step(-0.12, 0.2, tired[k])).max(crack(slabs[k].0, side / 2., 0.011));
        let lost = step(0.4, 0.5, tired[k] + broad[k] * 0.2) * step(0.45, 0.6, net[k].1) * (1. - split);
        *h -= split * 0.006 + lost * 0.007;
        *h += (net[k].1 - 0.5) * 0.0016 * weak;
        *a = scale(blend(*a, rgb(0x2f2c29), split * 0.85), 1. + (net[k].1 - 0.5) * 0.12 * weak);
        *a = blend(*a, scale(dust, 0.75 + grit[k] * 0.3), lost * 0.45);
        *r = mix(*r, 0.97, split.max(lost));
    });
    c
}

fn tarmac_patched(mut c: Canvas) -> Canvas {
    let n = c.n;
    let side = c.metres();
    let broad = octaves(n, 3, 4, 0.55, 1210);
    let grit = octaves(n, 160, 2, 0.6, 1220);
    let bend = octaves(n, 9, 4, 0.42, 1230);
    let slabs = cells(n, 3, 1240, &bend, 0.14);
    c.each(|k, h, a, r| {
        *h = grit[k] * 0.0006 + broad[k] * 0.0014;
        *a = scale(blend(rgb(0x565453), rgb(0x66625d), step(-0.4, 0.5, broad[k])), 1. + grit[k] * 0.2);
        *r = 0.87;
    });
    // Each mend was cut out as a rough rectangle and filled a little too high.
    let mut mended = vec![0f32; n * n];
    for i in 0..11 {
        let h = |k: i32| hash(i, k, 1250);
        let (cx, cy, half, long) = (h(0) * side, h(1) * side, 0.2 + h(2) * 0.5, 0.28 + h(3) * 1.);
        let (sin, cos) = ((h(4) - 0.5) * 0.3).sin_cos();
        let tone = 0.85 + h(5) * 1.1;
        for k in 0..n * n {
            let wrap = |v: f32| v - (v / side).round() * side;
            let (dx, dy) = (wrap((k % n) as f32 * c.texel - cx), wrap((k / n) as f32 * c.texel - cy));
            let (a, b) = (dx * cos + dy * sin, dy * cos - dx * sin);
            let inside = (half - a.abs()).min(long - b.abs()) + bend[k] * 0.06 + grit[k] * 0.004;
            if inside < 0. {
                continue;
            }
            let rim = step(0., 0.012, inside);
            c.height[k] = mix(c.height[k], 0.0065 + grit[k] * 0.0007 - step(0.02, 0.3, inside) * 0.002, rim);
            c.albedo[k] = blend(rgb(0x201f20), scale(rgb(0x434244), tone * (1. + grit[k] * 0.25)), step(0.004, 0.03, inside));
            c.rough[k] = 0.8;
            mended[k] = 1.;
        }
    }
    let base = c.height.clone();
    Scatter { seed: 1201, least: 0.0025, most: 0.0085, bias: 1.4, cover: 1.2, tall: (0.3, 0.65), sharp: (0.3, 0.9), rough: (0.68, 0.9), rolls: 0 }.lay(&mut c, |i, _| blend(chip(i, 1202, 0.8), rgb(0x5a5754), 0.4), |k, _| mended[k] == 0.);
    Scatter { seed: 1203, least: 0.0024, most: 0.007, bias: 1.4, cover: 1.0, tall: (0.3, 0.6), sharp: (0.3, 0.9), rough: (0.65, 0.85), rolls: 0 }.lay(&mut c, |i, _| blend(chip(i, 1204, 0.55), rgb(0x3b3a3c), 0.5), |k, _| mended[k] == 1.);
    // Bitumen poured along the cracks lies on top, smooth and black.
    c.each(|k, h, a, r| {
        let seal = 1. - step(0.011, 0.019, slabs[k].0 * side / 3. + bend[k] * 0.012);
        *h = mix(*h, base[k].max(0.) + 0.0032, seal);
        *a = blend(*a, scale(rgb(0x1f1e20), 1. + broad[k] * 0.3), seal * 0.95);
        *r = mix(*r, 0.42, seal);
    });
    c
}

fn earth(c: &mut Canvas, seed: i32, dark: Rgb, light: Rgb, rise: f32) {
    let n = c.n;
    let broad = octaves(n, 3, 6, 0.55, seed);
    let grit = octaves(n, 96, 3, 0.65, seed + 10);
    c.each(|k, h, a, r| {
        *h = broad[k] * rise + grit[k] * 0.0012;
        *a = scale(blend(dark, light, step(-0.55, 0.55, broad[k] + grit[k] * 0.4)), 1. + grit[k] * 0.16);
        *r = 0.95;
    });
}

fn gravel(mut c: Canvas) -> Canvas {
    earth(&mut c, 1310, rgb(0x716451), rgb(0x897a64), 0.006);
    let few = octaves(c.n, 4, 3, 0.5, 1320);
    let tint = |i: i32, _: f32| blend(chip(i, 1302, 0.92), rgb(0x85775f), 0.25 + hash(i, 8, 1303) * 0.4);
    Scatter { seed: 1301, least: 0.004, most: 0.034, bias: 3.2, cover: 1.25, tall: (0.45, 0.85), sharp: (0.45, 1.), rough: (0.78, 0.95), rolls: 3 }.lay(&mut c, tint, |k, r| r < 0.007 || few[k] > -0.75 + r * 9.);
    c
}

fn dirt(mut c: Canvas) -> Canvas {
    earth(&mut c, 1410, rgb(0x705a42), rgb(0x867052), 0.016);
    let n = c.n;
    let side = c.metres();
    let bend = octaves(n, 12, 4, 0.6, 1420);
    let dried = cells(n, 26, 1430, &bend, 0.6);
    let where_dry = octaves(n, 3, 2, 0.5, 1440);
    let clods = ridges(n, 22, 3, 0.55, 1450);
    c.each(|k, h, a, _| {
        let split = crack(dried[k].0, side / 26., 0.006) * step(0.05, 0.35, where_dry[k]);
        *h += clods[k] * 0.004 - split * 0.007;
        *a = blend(*a, rgb(0x46372a), split * 0.7);
    });
    let tint = |i: i32, _: f32| blend(chip(i, 1402, 0.8), rgb(0x7a654c), 0.6);
    Scatter { seed: 1401, least: 0.0035, most: 0.03, bias: 7., cover: 0.12, tall: (0.3, 0.6), sharp: (0.1, 0.8), rough: (0.8, 0.95), rolls: 0 }.lay(&mut c, tint, ALWAYS);
    c
}

/// Blades of grass over soil, thick in clumps and thin between them.
fn turf(c: &mut Canvas, seed: i32, count: usize, tints: [Rgb; 4], clumps: &[f32]) {
    let side = c.metres();
    let n = c.n;
    for i in 0..count as i32 {
        let h = |k: i32| hash(i, k, seed);
        let (x, y) = (h(0) * side, h(1) * side);
        let thick = clumps[(y / c.texel) as usize % n * n + (x / c.texel) as usize % n];
        if h(2) > 0.62 + thick * 0.9 {
            continue;
        }
        let long = (0.03 + h(3) * 0.055) * (1. + thick * 0.35);
        let up = 0.004 + 0.02 * (i as f32 / count as f32) + thick * 0.01;
        let t = h(4) + thick * 0.25;
        let tint = if t < 0.16 { tints[3] } else if t < 0.55 { blend(tints[0], tints[1], (t - 0.16) / 0.39) } else { blend(tints[1], tints[2], ((t - 0.55) / 0.5).min(1.)) };
        c.blade(x, y, turn_of(i, seed), long, 0.0042 + h(5) * 0.0038, (h(6) - 0.5) * 0.9, up * 0.6, up + long * 0.12, scale(tint, 0.7 + 0.4 * (i as f32 / count as f32)), 0.62 + h(7) * 0.2, false);
    }
}

fn grass(mut c: Canvas) -> Canvas {
    earth(&mut c, 1510, rgb(0x3d3524), rgb(0x5a4d33), 0.01);
    let clumps = octaves(c.n, 6, 4, 0.6, 1520);
    c.each(|k, h, _, _| *h += clumps[k] * 0.008);
    let tints = [rgb(0x52632a), rgb(0x6c7d38), rgb(0x8c9a4e), rgb(0xa8985e)];
    let count = (c.metres() * c.metres() * 14000.) as usize;
    turf(&mut c, 1501, count, tints, &clumps);
    // Small round leaves of clover and plantain.
    let side = c.metres();
    for i in 0..520 {
        let h = |k: i32| hash(i, k, 1530);
        let (x, y) = (h(0) * side, h(1) * side);
        let thick = clumps[(y / c.texel) as usize % c.n * c.n + (x / c.texel) as usize % c.n];
        if thick < -0.1 {
            continue;
        }
        let from = turn_of(i, 1531);
        for leaf in 0..3 {
            let a = from + leaf as f32 * 2.1;
            c.blade(x, y, a, 0.011 + h(2) * 0.007, 0.008 + h(3) * 0.004, 0., 0.034 + thick * 0.012, 0.037 + thick * 0.012, scale(rgb(0x55702f), 0.85 + h(4) * 0.4), 0.55, false);
        }
    }
    c
}

fn forest_floor(mut c: Canvas) -> Canvas {
    earth(&mut c, 1610, rgb(0x33271b), rgb(0x4d3b29), 0.012);
    let n = c.n;
    let side = c.metres();
    let drifts = octaves(n, 4, 4, 0.6, 1620);
    let count = (side * side * 7800.) as i32;
    for i in 0..count {
        let h = |k: i32| hash(i, k, 1601);
        let (x, y) = (h(0) * side, h(1) * side);
        let deep = drifts[(y / c.texel) as usize % n * n + (x / c.texel) as usize % n];
        if h(2) > 0.78 + deep * 0.8 {
            continue;
        }
        let t = h(3);
        let tint = if t < 0.42 { rgb(0x73583c) } else if t < 0.74 { rgb(0x866a4a) } else if t < 0.94 { rgb(0x584330) } else { rgb(0xa08a66) };
        let up = 0.003 + 0.01 * (i as f32 / count as f32) + deep * 0.006;
        // Needles of a pine fall in twos and threes.
        let angle = turn_of(i, 1602);
        for q in 0..2 {
            c.blade(x, y, angle + q as f32 * (0.08 + h(4) * 0.25), 0.045 + h(5) * 0.05, 0.0022, (h(6 + q) - 0.5) * 0.35, up, up + 0.004 * h(8), scale(tint, 0.72 + 0.34 * (i as f32 / count as f32)), 0.78, true);
        }
    }
    // Moss creeps over whatever stays damp.
    let moss = octaves(n, 5, 5, 0.6, 1630);
    let fur = octaves(n, 128, 2, 0.7, 1640);
    c.each(|k, h, a, r| {
        let on = step(0.3, 0.5, moss[k] + fur[k] * 0.12);
        *h += on * (0.012 + fur[k] * 0.005);
        *a = blend(*a, scale(rgb(0x4f5f2a), 0.9 + fur[k] * 0.5), on * 0.9);
        *r = mix(*r, 0.92, on);
    });
    for i in 0..60 {
        let h = |k: i32| hash(i, k, 1650);
        let (long, wide) = (0.08 + h(2) * 0.24, 0.004 + h(3) * h(3) * 0.009);
        c.blade(h(0) * side, h(1) * side, turn_of(i, 1651), long, wide, (h(4) - 0.5) * 0.3, 0.02, 0.022, blend(rgb(0x5a4a3a), rgb(0x7f7060), h(5)), 0.85, true);
    }
    // Leaves of rhododendron and oak, and a few cones.
    for i in 0..230 {
        let h = |k: i32| hash(i, k, 1660);
c.leaf(h(0) * side, h(1) * side, turn_of(i, 1661), 0.03 + h(2) * 0.04, 0.32 + h(3) * 0.2, 0.017 + h(6) * 0.006, blend(rgb(0x6b4a30), rgb(0x94734c), h(5)), 0.68);
    }
    for i in 0..16 {
        let h = |k: i32| hash(i, k, 1670);
        let (x, y, angle) = (h(0) * side, h(1) * side, turn_of(i, 1671));
        for q in 0..9 {
            let on = q as f32 / 8.;
            let (s, co) = angle.sin_cos();
            let r = 0.02 * (1. - (on - 0.4).powi(2) * 2.);
            c.put(&Stone { x: x + co * on * 0.06, y: y + s * on * 0.06, radius: r * 0.75, tall: 1.1, sharp: 0.55, tint: scale(rgb(0x6b4c30), 0.7 + (q % 2) as f32 * 0.4), rough: 0.8, seed: 16700 + i * 16 + q });
        }
    }
    c
}

fn scree(mut c: Canvas) -> Canvas {
    earth(&mut c, 1910, rgb(0x5e564c), rgb(0x80766a), 0.02);
    let tint = |i: i32, _: f32| {
        let (r, t) = (hash(i, 8, 1903), hash(i, 9, 1903));
        let stone = if r < 0.5 { rgb(0x7f7a72) } else if r < 0.72 { rgb(0x8d8578) } else if r < 0.9 { rgb(0x6b6965) } else { rgb(0x968b7a) };
        scale(stone, 0.72 + t * 0.42)
    };
    Scatter { seed: 1901, least: 0.012, most: 0.2, bias: 4.2, cover: 2.6, tall: (0.45, 0.9), sharp: (0.75, 1.), rough: (0.8, 0.95), rolls: 6 }.lay(&mut c, tint, ALWAYS);
    // Frost keeps splitting them, and the splinters lie in the gaps.
    let grain = octaves(c.n, 90, 3, 0.6, 1920);
    c.each(|k, h, a, _| {
        *h += grain[k] * 0.0011;
        *a = scale(*a, 1. + grain[k] * 0.16);
    });
    c
}

fn snow(mut c: Canvas) -> Canvas {
    let n = c.n;
    let broad = octaves(n, 2, 4, 0.5, 2010);
    let fine = octaves(n, 40, 4, 0.6, 2020);
    let long = octaves(n, 5, 3, 0.55, 2030);
    c.each(|k, h, a, r| {
        // The wind carves low ridges, steep on one side.
        let (x, y) = ((k % n) as f32 / n as f32, (k / n) as f32 / n as f32);
        let phase = (x * 2. + y * 11.) + broad[k] * 1.1 + long[k] * 0.5;
        let t = phase - phase.floor();
        let ridge = if t < 0.78 { step(0., 0.78, t) } else { 1. - step(0.78, 1., t) };
        let strength = step(-0.25, 0.45, long[k]);
        *h = broad[k] * 0.03 + ridge * 0.014 * strength + fine[k] * 0.0022;
        *a = scale([0.83, 0.86, 0.9], 0.985 + fine[k] * 0.045 + broad[k] * 0.02);
        *r = 0.74 + fine[k] * 0.12 - ridge * strength * 0.1;
    });
    c
}

fn mud(mut c: Canvas) -> Canvas {
    let n = c.n;
    let broad = octaves(n, 3, 5, 0.5, 2110);
    let bend = octaves(n, 12, 3, 0.5, 2120);
    let lumps = cells(n, 21, 2125, &bend, 0.8);
    let small = cells(n, 54, 2127, &bend, 0.8);
    let grit = octaves(n, 96, 3, 0.6, 2130);
    c.each(|k, h, a, r| {
        // Clods that feet and wheels have squeezed out, soft at their edges.
        let clod = |(edge, id): (f32, f32)| step(0., 0.32, edge) * (0.25 + id * 0.75);
        *h = broad[k] * 0.026 + clod(lumps[k]) * 0.013 * step(-0.5, 0.3, broad[k]) + clod(small[k]) * 0.0045 + grit[k] * 0.0008;
        // Water stands level in the hollows, and what sticks out has begun to dry.
        let level = -0.004;
        let under = step(0.0012, -0.0012, *h - level);
        let dry = step(level, 0.03, *h);
        *h = mix(*h, level, under);
        *a = scale(blend(rgb(0x44352a), rgb(0x6d573f), dry), 1. + grit[k] * 0.14 * (1. - under));
        *a = blend(*a, rgb(0x2e261d), under);
        *r = mix(mix(0.42, 0.88, dry) + grit[k] * 0.05, 0.07, under);
    });
    let tint = |i: i32, _: f32| blend(chip(i, 2102, 0.7), rgb(0x584634), 0.55);
    Scatter { seed: 2101, least: 0.004, most: 0.024, bias: 6., cover: 0.045, tall: (0.3, 0.6), sharp: (0., 0.6), rough: (0.4, 0.8), rolls: 0 }.lay(&mut c, tint, ALWAYS);
    c
}

fn sand(mut c: Canvas) -> Canvas {
    let n = c.n;
    let broad = octaves(n, 2, 4, 0.5, 2310);
    let bend = octaves(n, 4, 3, 0.5, 2320);
    let grain = octaves(n, 170, 2, 0.7, 2330);
    let speck = noise(n, 256, 2340);
    c.each(|k, h, a, r| {
        let (x, y) = ((k % n) as f32 / n as f32, (k / n) as f32 / n as f32);
        // Ripples a hand's breadth apart, gentle on the side that the water came from.
        let phase = x * 5. + y * 27. + bend[k] * 1.9;
        let t = phase - phase.floor();
        let wave = if t < 0.68 { step(0., 0.68, t) } else { 1. - step(0.68, 1., t) };
        let here = step(-0.5, 0.35, broad[k]);
        *h = broad[k] * 0.013 + wave * 0.007 * here + grain[k] * 0.0006;
        let dark = step(0.45, 0.7, speck[k]);
        *a = blend(scale(blend(rgb(0x978a72), rgb(0xaea188), step(-0.5, 0.7, broad[k] * 0.4 + wave * 0.5 * here)), 1. + grain[k] * 0.16), rgb(0x57524b), dark * 0.45);
        *r = 0.93;
    });
    let tint = |i: i32, _: f32| blend(chip(i, 2302, 1.), rgb(0x978a72), 0.4);
    Scatter { seed: 2301, least: 0.0035, most: 0.022, bias: 6., cover: 0.022, tall: (0.4, 0.7), sharp: (0., 0.35), rough: (0.6, 0.9), rolls: 0 }.lay(&mut c, tint, ALWAYS);
    c
}

/// Pictures of real ground as `scripts/materials.py` packs them: normals, brightness around 128, and hollows.
struct Scan {
    normals: Vec<[f32; 2]>,
    /// About −1 to 1.
    light: Plane,
    open: Plane,
    /// In texels of the scan at the size that it is wanted.
    height: Plane,
}

fn scan(bytes: &[u8], n: usize) -> Scan {
    let mut reader = png::Decoder::new(bytes).read_info().expect("a scan that is built in");
    let mut texels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut texels).expect("a scan that is built in");
    let side = info.width as usize;
    assert!(info.color_type == png::ColorType::Rgba && side.is_multiple_of_size(n), "a square scan with four channels");
    let by = side / n;
    let mean = |x: usize, y: usize, c: usize| -> f32 {
        let mut sum = 0u32;
        for j in 0..by {
            for i in 0..by {
                sum += texels[((y * by + j) * side + x * by + i) * 4 + c] as u32;
            }
        }
        sum as f32 / (by * by) as f32
    };
    let plane = |c: usize| -> Plane { (0..n * n).map(|k| mean(k % n, k / n, c)).collect() };
    let (a, b) = (plane(0), plane(1));
    let average = |p: &[f32]| p.iter().sum::<f32>() / p.len() as f32;
    // The scans lean a little as a whole, and ground that leans would be lit wrongly.
    let (la, lb) = (average(&a), average(&b));
    let normals: Vec<[f32; 2]> = a.iter().zip(&b).map(|(a, b)| [((a - la) / 127.5).clamp(-0.94, 0.94), ((b - lb) / 127.5).clamp(-0.94, 0.94)]).collect();
    let slope = |c: usize| -> Plane { normals.iter().map(|v| -v[c] / (1. - v[0] * v[0] - v[1] * v[1]).max(0.08).sqrt()).collect() };
    let height = integrate(&slope(0), &slope(1), n);
    Scan { normals, light: plane(2).iter().map(|v| (v - 127.5) / 127.5).collect(), open: plane(3).iter().map(|v| v / 255.).collect(), height }
}

trait Whole {
    fn is_multiple_of_size(self, n: usize) -> bool;
}
impl Whole for usize {
    fn is_multiple_of_size(self, n: usize) -> bool {
        n > 0 && self % n == 0
    }
}

macro_rules! material {
    ($name:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/materials/", $name, ".png"))
    };
}

/// Leaves out what is wider than a share of the scan, so that slabs keep their height and the whole stays level.
fn level(height: &mut [f32], n: usize, reach: usize, keep: f32) {
    let wide = blurred(&blurred(height, n, reach), n, reach / 2);
    height.iter_mut().zip(wide).for_each(|(h, w)| *h -= w * (1. - keep));
}

fn strata(mut c: Canvas) -> DetailLayer {
    let n = c.n;
    let mut s = scan(material!("cliff_side"), n);
    level(&mut s.height, n, n / 6, 0.4);
    // Each bed was laid down in its own time and rusts in its own way.
    let bed = octaves(n, 2, 5, 0.6, 1710);
    let stain = octaves(n, 5, 4, 0.55, 1720);
    let texel = c.texel;
    c.each(|k, h, a, r| {
        *h = s.height[k] * texel;
        let along = bed[k / n * n + (k % n) / 8];
        let warm = step(-0.35, 0.45, along * 0.8 + stain[k] * 0.5);
        let stone = blend(rgb(0x7f7a73), rgb(0x9a8a74), warm);
        *a = scale(stone, (1. + s.light[k] * 1.25).max(0.16));
        *a = blend(*a, rgb(0x7a5a3e), step(0.2, 0.7, stain[k] - s.light[k] * 0.4) * 0.35);
        *r = 0.86 - s.light[k] * 0.12;
    });
    packed(c, &s.normals, &s.open)
}

fn crag(mut c: Canvas) -> DetailLayer {
    let n = c.n;
    let mut s = scan(material!("aerial_rocks_02"), n);
    level(&mut s.height, n, n / 8, 0.4);
    let stain = octaves(n, 6, 4, 0.55, 1820);
    let texel = c.texel;
    c.each(|k, h, a, r| {
        *h = s.height[k] * texel;
        // Bright texels are bare slabs, and what lies between them is earth and lichen.
        let bare = step(-0.25, 0.3, s.light[k]);
        let stone = blend(rgb(0x827d75), rgb(0x958a78), step(-0.4, 0.4, stain[k]));
        *a = blend(scale(rgb(0x6b6350), 1.05 + s.light[k] * 0.9), scale(stone, 0.86 + s.light[k] * 0.62), bare);
        *r = mix(0.95, 0.84, bare);
    });
    packed(c, &s.normals, &s.open)
}

/// Lays stones on top of a scan, whose normals then no longer count under them.
fn laid_on(c: Canvas, before: &[f32], s: Scan) -> DetailLayer {
    let n = c.n;
    let fresh = normals_of(&c, 1.5);
    let open = c.open();
    let mut normals = s.normals;
    let mut sky = s.open;
    for k in 0..n * n {
        if c.height[k] > before[k] + 1e-6 {
            normals[k] = fresh[k];
            sky[k] = open[k];
        } else {
            sky[k] = sky[k].min(0.35 + 0.65 * open[k]);
        }
    }
    packed(c, &normals, &sky)
}

fn river_stones(mut c: Canvas) -> DetailLayer {
    let n = c.n;
    let mut s = scan(material!("river_small_rocks"), n);
    level(&mut s.height, n, n / 12, 0.3);
    let texel = c.texel;
    c.each(|k, h, a, r| {
        *h = s.height[k] * texel;
        *a = scale(rgb(0x868279), (1. + s.light[k] * 1.15).max(0.14));
        *r = 0.82;
    });
    let before = c.height.clone();
    // The granite of the high mountains comes down as pale cobbles, among slate and rusty sandstone.
    let tint = |i: i32, _: f32| {
        let (r, t) = (hash(i, 8, 2203), hash(i, 9, 2203));
        let stone = if r < 0.46 { rgb(0x928f89) } else if r < 0.72 { rgb(0x737373) } else if r < 0.86 { rgb(0x877d70) } else { rgb(0xa5a199) };
        scale(stone, 0.75 + t * 0.4)
    };
    Scatter { seed: 2201, least: 0.014, most: 0.13, bias: 2.4, cover: 0.85, tall: (0.42, 0.7), sharp: (0., 0.16), rough: (0.55, 0.8), rolls: 6 }.lay(&mut c, tint, ALWAYS);
    let speck = octaves(n, 180, 2, 0.8, 2210);
    for k in 0..n * n {
        if c.height[k] > before[k] {
            c.albedo[k] = scale(c.albedo[k], 1. + speck[k] * 0.28);
        }
    }
    laid_on(c, &before, s)
}

fn meadow(mut c: Canvas) -> DetailLayer {
    let n = c.n;
    let mut s = scan(material!("aerial_grass_rock"), n);
    level(&mut s.height, n, n / 8, 0.3);
    let texel = c.texel;
    let lush = octaves(n, 4, 4, 0.55, 2410);
    c.each(|k, h, a, r| {
        *h = s.height[k] * texel;
        // Pale specks are stones.
        let stone = step(0.42, 0.7, s.light[k]);
        let green = blend(rgb(0x7f7f4a), rgb(0x6b783d), step(-0.5, 0.5, lush[k] - s.light[k] * 0.5));
        *a = blend(scale(green, 1. + s.light[k] * 1.1), rgb(0x99948a), stone);
        *r = mix(0.92, 0.85, stone);
    });
    packed(c, &s.normals, &s.open)
}

/// Texels along one side of the picture of noise.
pub const NOISE_SIZE: usize = 256;

/// Four patterns that have nothing to do with each other, for whatever should not look even: two of soft clouds, one of
/// winding ridges and one of patches. Linear, and repeating.
pub fn bake_noise(n: usize) -> Vec<u8> {
    let (a, b) = (octaves(n, 5, 5, 0.55, 2510), octaves(n, 5, 5, 0.55, 2520));
    let c = ridges(n, 6, 4, 0.5, 2530);
    let bend = octaves(n, 8, 3, 0.5, 2540);
    let d = cells(n, 9, 2550, &bend, 0.7);
    // Spread out until each pattern uses the whole range evenly, so that a share of it can be asked for by its value.
    let even = |values: Plane| -> Vec<u8> {
        let mut order: Vec<u32> = (0..values.len() as u32).collect();
        order.sort_unstable_by(|a, b| values[*a as usize].total_cmp(&values[*b as usize]));
        let mut out = vec![0; values.len()];
        order.iter().enumerate().for_each(|(rank, k)| out[*k as usize] = (rank * 256 / values.len()) as u8);
        out
    };
    let patches: Plane = d.iter().map(|(edge, id)| id * 0.85 + (edge * 4.).min(1.) * 0.15).collect();
    let planes = [even(a), even(b), even(c), even(patches)];
    (0..n * n).flat_map(|k| [planes[0][k], planes[1][k], planes[2][k], planes[3][k]]).collect()
}
