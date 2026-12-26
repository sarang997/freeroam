//! Noise that every shader shares, made once at the start. All of it repeats without a seam.
use rayon::prelude::*;

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

fn part(h: u32, shift: u32) -> f32 {
    ((h >> shift) & 0x3ff) as f32 / 1023.
}

/// Smooth lumps from −1 to 1 that repeat every `n` cells.
fn lumps(p: [f32; 3], n: i32, seed: u32) -> f32 {
    let cell = p.map(|v| v.floor() as i32);
    let t: [f32; 3] = std::array::from_fn(|i| p[i] - p[i].floor());
    let s = t.map(|v| v * v * v * (v * (v * 6. - 15.) + 10.));
    let mut sum = 0.;
    for k in 0..8 {
        let o = [k & 1, k >> 1 & 1, k >> 2 & 1];
        let c: [i32; 3] = std::array::from_fn(|i| (cell[i] + o[i]).rem_euclid(n));
        let h = hash(c[0], c[1], c[2], seed);
        let mut dot = 0.;
        let mut weight = 1.;
        for i in 0..3 {
            dot += (part(h, i as u32 * 10) * 2. - 1.) * (t[i] - o[i] as f32);
            weight *= if o[i] == 1 { s[i] } else { 1. - s[i] };
        }
        sum += dot * weight;
    }
    sum
}

/// Closeness to the nearest of many scattered points, 0 to 1.
fn cells(p: [f32; 3], n: i32, seed: u32, flat: bool) -> f32 {
    let cell = p.map(|v| v.floor() as i32);
    let mut best = 9f32;
    let deep = if flat { 0..=0 } else { -1..=1 };
    for dz in deep {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let w = c.map(|v| v.rem_euclid(n));
                let h = hash(w[0], w[1], w[2], seed);
                let d: [f32; 3] =
                    std::array::from_fn(|i| c[i] as f32 + part(h, i as u32 * 10) - p[i]);
                let z = if flat { 0. } else { d[2] };
                best = best.min(d[0] * d[0] + d[1] * d[1] + z * z);
            }
        }
    }
    1. - best.sqrt().min(1.)
}

pub(super) fn layered(p: [f32; 3], n: i32, seed: u32, octaves: u32) -> f32 {
    let (mut sum, mut gain, mut scale) = (0., 0.5, 1);
    for o in 0..octaves {
        sum += gain * lumps(p.map(|v| v * scale as f32), n * scale, seed + o);
        gain *= 0.5;
        scale *= 2;
    }
    sum
}

fn byte(v: f32) -> u8 {
    (v.clamp(0., 1.) * 255. + 0.5) as u8
}

/// Four kinds of noise in one square picture: broad lumps, medium lumps, cells, fine grain.
pub fn flat(side: usize) -> Vec<u8> {
    (0..side * side)
        .into_par_iter()
        .flat_map_iter(|i| {
            let (u, v) = (
                (i % side) as f32 / side as f32,
                (i / side) as f32 / side as f32,
            );
            let at = |n: i32| [u * n as f32, v * n as f32, 0.5];
            [
                byte(0.5 + 0.95 * layered(at(4), 4, 1, 6)),
                byte(0.5 + 0.95 * layered(at(16), 16, 11, 5)),
                byte(cells(at(24), 24, 21, true) * 0.7 + cells(at(56), 56, 22, true) * 0.3),
                part(hash(i as i32, 7, 3, 31), 4).mul_add(255., 0.) as u8,
            ]
        })
        .collect()
}

/// Billows for clouds in a cube: whole shapes, and the curls at their edges.
pub fn billows(side: usize) -> Vec<u8> {
    (0..side * side * side)
        .into_par_iter()
        .flat_map_iter(|i| {
            let s = side as f32;
            let (x, y, z) = (
                (i % side) as f32 / s,
                (i / side % side) as f32 / s,
                (i / side / side) as f32 / s,
            );
            let at = |n: i32| [x * n as f32, y * n as f32, z * n as f32];
            let round = cells(at(4), 4, 41, false) * 0.625
                + cells(at(8), 8, 42, false) * 0.25
                + cells(at(16), 16, 43, false) * 0.125;
            let smooth = 0.5 + layered(at(4), 4, 51, 4);
            // Lumps that swell out of round cells.
            let shape = (smooth - (1. - round) * 0.55) / 0.72 + 0.12;
            let curl = cells(at(12), 12, 61, false) * 0.65 + cells(at(24), 24, 62, false) * 0.35;
            [byte(shape), byte(curl)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_repeats_and_uses_its_range() {
        for p in [[0.3, 2.7, 1.1], [3.9, 0.02, 3.5]] {
            let q = [p[0] + 4., p[1] - 4., p[2] + 8.];
            assert!((lumps(p, 4, 9) - lumps(q, 4, 9)).abs() < 1e-4);
            assert!((cells(p, 4, 9, false) - cells(q, 4, 9, false)).abs() < 1e-4);
        }
        let side = 64;
        let n = flat(side);
        for c in 0..4 {
            let v: Vec<f32> = n.iter().skip(c).step_by(4).map(|v| *v as f32).collect();
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            let spread =
                (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
            assert!((60. ..200.).contains(&mean) && spread > 18., "{c} {mean} {spread}");
        }
    }
}
