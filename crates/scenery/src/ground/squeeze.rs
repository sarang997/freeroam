//! Packs pictures of materials into blocks of 4 × 4 texels that the graphics card reads directly. That takes a third of the
//! memory, and more of what is drawn fits into its caches. Every Mac can read these formats (BC5 and BC7).
use super::detail::{to_linear, to_srgb, DetailLayer, DetailSet};
use rayon::prelude::*;

/// One size of one material, in blocks of 16 bytes, by row and then column.
pub struct Level {
    pub size: usize,
    /// BC7, sRGB: colour, and height in alpha.
    pub look: Vec<u8>,
    /// BC5: slope toward +X and +Z, 0.5 being level.
    pub normal: Vec<u8>,
    /// BC5: roughness and open sky.
    pub feel: Vec<u8>,
}

/// Every size of every material, down to 4 texels across. `levels[layer][level]`.
pub fn squeeze(set: &DetailSet) -> Vec<Vec<Level>> {
    set.layers.par_iter().map(|layer| levels_of(layer, set.size).par_iter().map(|(n, look, feel)| pack(*n, look, feel)).collect()).collect()
}

type Texels = Vec<[f32; 4]>;

/// Smaller copies: colours are averaged as light. Where normals disagree the surface becomes rougher instead, so that wet
/// gravel does not start to glitter with distance.
pub fn levels_of(layer: &DetailLayer, size: usize) -> Vec<(usize, Texels, Texels)> {
    let table: Vec<f32> = (0..=255).map(to_linear).collect();
    let look: Texels = layer.look.chunks_exact(4).map(|t| [table[t[0] as usize], table[t[1] as usize], table[t[2] as usize], t[3] as f32 / 255.]).collect();
    let feel: Texels = layer.feel.chunks_exact(4).map(|t| [t[0] as f32 / 127.5 - 1., t[1] as f32 / 127.5 - 1., t[2] as f32 / 255., t[3] as f32 / 255.]).collect();
    let mut out = vec![(size, look, feel)];
    while out.last().unwrap().0 > 4 {
        let (n, look, feel) = out.last().unwrap();
        let half = n / 2;
        let four = |k: usize| -> [usize; 4] {
            let at = k / half * 2 * n + k % half * 2;
            [at, at + 1, at + n, at + n + 1]
        };
        let next = |from: &Texels| -> Texels { (0..half * half).map(|k| std::array::from_fn(|c| four(k).iter().map(|i| from[*i][c]).sum::<f32>() * 0.25)).collect() };
        let smaller = next(look);
        let mut rougher = next(feel);
        for (k, t) in rougher.iter_mut().enumerate() {
            // How far apart the normals point adds to the width of highlights. Both are squared, as in GGX.
            let spread = four(k).iter().map(|i| (feel[*i][0] - t[0]).powi(2) + (feel[*i][1] - t[1]).powi(2)).sum::<f32>() * 0.25;
            t[2] = (t[2].powi(4) + spread * 0.5).min(1.).powf(0.25);
        }
        out.push((half, smaller, rougher));
    }
    out
}

fn pack(n: usize, look: &Texels, feel: &Texels) -> Level {
    let side = n / 4;
    let mut level = Level { size: n, look: Vec::with_capacity(n * n), normal: Vec::with_capacity(n * n), feel: Vec::with_capacity(n * n) };
    let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    for b in 0..side * side {
        let first = b / side * 4 * n + b % side * 4;
        let at = |i: usize| first + i / 4 * n + i % 4;
        level.look.extend(bc7(&std::array::from_fn(|i| {
            let t = look[at(i)];
            [to_srgb(t[0]), to_srgb(t[1]), to_srgb(t[2]), byte(t[3])]
        })));
        for c in 0..2 {
            level.normal.extend(bc4(&std::array::from_fn(|i| byte(feel[at(i)][c] * 0.5 + 0.5))));
        }
        for c in 2..4 {
            level.feel.extend(bc4(&std::array::from_fn(|i| byte(feel[at(i)][c]))));
        }
    }
    level
}

/// One channel of sixteen texels in eight bytes: the two ends, and for each texel how far it lies between them.
pub fn bc4(v: &[u8; 16]) -> [u8; 8] {
    let (low, high) = v.iter().fold((255, 0), |(a, b), v| (a.min(*v), b.max(*v)));
    let mut bits = 0u64;
    if high > low {
        let span = (high - low) as u32;
        for (i, v) in v.iter().enumerate() {
            // Steps are counted from the high end: 0 is the high end, 1 the low end, and 2 to 7 lie between.
            let k = ((high - v) as u32 * 14 + span) / (span * 2);
            let code = [0u64, 2, 3, 4, 5, 6, 7, 1][k as usize];
            bits |= code << (i * 3);
        }
    }
    let b = bits.to_le_bytes();
    [high, low, b[0], b[1], b[2], b[3], b[4], b[5]]
}

const WEIGHTS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// Sixteen texels in sixteen bytes. Only mode 6 is used: one line through all four channels with sixteen steps on it,
/// which suits stones and earth, whose colours vary mostly in brightness.
pub fn bc7(t: &[[u8; 4]; 16]) -> [u8; 16] {
    let p: [[f32; 4]; 16] = t.map(|t| t.map(|v| v as f32));
    let mean: [f32; 4] = std::array::from_fn(|c| p.iter().map(|t| t[c]).sum::<f32>() / 16.);
    // The direction in which they vary most, found by letting it pull itself straight.
    let mut spread = [[0f32; 4]; 4];
    for t in &p {
        for a in 0..4 {
            for b in 0..4 {
                spread[a][b] += (t[a] - mean[a]) * (t[b] - mean[b]);
            }
        }
    }
    let mut axis = [1f32, 1., 1., 1.];
    for _ in 0..5 {
        let next: [f32; 4] = std::array::from_fn(|a| (0..4).map(|b| spread[a][b] * axis[b]).sum());
        let l = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if l < 1e-3 {
            break;
        }
        axis = next.map(|v| v / l);
    }
    let on = |t: &[f32; 4]| (0..4).map(|c| (t[c] - mean[c]) * axis[c]).sum::<f32>();
    let (low, high) = p.iter().map(on).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let mut ends = [low, high].map(|v| -> [f32; 4] { std::array::from_fn(|c| mean[c] + axis[c] * v) });
    let mut best = (f32::MAX, [0u8; 16]);
    for _ in 0..2 {
        let (error, steps, block) = fit(&p, &ends);
        if error < best.0 {
            best = (error, block);
        }
        // The best ends for these steps, by least squares.
        let (mut aa, mut ab, mut bb, mut at, mut bt) = (0f32, 0f32, 0f32, [0f32; 4], [0f32; 4]);
        for (t, s) in p.iter().zip(steps) {
            let b = WEIGHTS[s] as f32 / 64.;
            let a = 1. - b;
            aa += a * a;
            ab += a * b;
            bb += b * b;
            for c in 0..4 {
                at[c] += a * t[c];
                bt[c] += b * t[c];
            }
        }
        let d = aa * bb - ab * ab;
        if d < 1e-3 {
            break;
        }
        ends = [std::array::from_fn(|c| (at[c] * bb - bt[c] * ab) / d), std::array::from_fn(|c| (bt[c] * aa - at[c] * ab) / d)];
    }
    best.1
}

/// Rounds the ends to what can be stored, finds the nearest step for every texel and writes the block.
fn fit(p: &[[f32; 4]; 16], ends: &[[f32; 4]; 2]) -> (f32, [usize; 16], [u8; 16]) {
    // Seven bits for each channel, and one lowest bit that all channels of an end share.
    let mut stored = [([0i32; 4], 0i32); 2];
    for (e, s) in ends.iter().zip(&mut stored) {
        let mut least = f32::MAX;
        for low in 0..2 {
            let q: [i32; 4] = std::array::from_fn(|c| (((e[c] - low as f32) * 0.5).round() as i32).clamp(0, 127));
            let off = (0..4).map(|c| ((q[c] * 2 + low) as f32 - e[c]).powi(2)).sum::<f32>();
            if off < least {
                (least, *s) = (off, (q, low));
            }
        }
    }
    let full = stored.map(|(q, low)| q.map(|v| v * 2 + low));
    let line: [f32; 4] = std::array::from_fn(|c| (full[1][c] - full[0][c]) as f32);
    let l2 = line.iter().map(|v| v * v).sum::<f32>().max(1e-6);
    let mut steps = [0; 16];
    let mut error = 0.;
    for (t, step) in p.iter().zip(&mut steps) {
        let on = (0..4).map(|c| (t[c] - full[0][c] as f32) * line[c]).sum::<f32>() / l2;
        // Steps are nearly even, so the right one is this one or a neighbour.
        let guess = (on * 15.).round().clamp(0., 15.) as usize;
        let mut least = f32::MAX;
        for s in guess.saturating_sub(1)..=(guess + 1).min(15) {
            let off = (0..4).map(|c| (((64 - WEIGHTS[s]) * full[0][c] + WEIGHTS[s] * full[1][c] + 32) >> 6) as f32 - t[c]).map(|v| v * v).sum::<f32>();
            if off < least {
                (least, *step) = (off, s);
            }
        }
        error += least;
    }
    // The first texel is stored without its highest bit, so it has to lie in the first half.
    let turned = steps[0] > 7;
    let (a, b) = if turned { (1, 0) } else { (0, 1) };
    let mut bits = 1u128 << 6;
    let mut at = 7;
    let mut put = |v: i32, n: u32| {
        bits |= (v as u128) << at;
        at += n;
    };
    for c in 0..4 {
        put(stored[a].0[c], 7);
        put(stored[b].0[c], 7);
    }
    put(stored[a].1, 1);
    put(stored[b].1, 1);
    for (i, s) in steps.iter().enumerate() {
        put(if turned { 15 - *s } else { *s } as i32, if i == 0 { 3 } else { 4 });
    }
    (error, steps, bits.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::canvas::hash;

    fn read4(b: &[u8; 8]) -> [u8; 16] {
        let (high, low) = (b[0] as u32, b[1] as u32);
        let bits = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
        std::array::from_fn(|i| match (bits >> (i * 3) & 7) as u32 {
            0 => high as u8,
            1 => low as u8,
            k => ((high * (8 - k) + low * (k - 1) + 3) / 7) as u8,
        })
    }

    fn read7(b: &[u8; 16]) -> [[u8; 4]; 16] {
        let bits = u128::from_le_bytes(*b);
        assert_eq!(bits & 127, 64, "mode 6");
        let mut at = 7;
        let mut take = |n: u32| {
            let v = (bits >> at & ((1 << n) - 1)) as i32;
            at += n;
            v
        };
        let mut ends = [[0; 4]; 2];
        for c in 0..4 {
            ends[0][c] = take(7) * 2;
            ends[1][c] = take(7) * 2;
        }
        for e in &mut ends {
            let low = take(1);
            e.iter_mut().for_each(|v| *v += low);
        }
        std::array::from_fn(|i| {
            let w = WEIGHTS[take(if i == 0 { 3 } else { 4 }) as usize];
            std::array::from_fn(|c| (((64 - w) * ends[0][c] + w * ends[1][c] + 32) >> 6) as u8)
        })
    }

    #[test]
    fn blocks_hold_what_was_put_in() {
        let mut worst = 0f32;
        for q in 0..400 {
            let h = |k: i32| hash(q, k, 9);
            let single: [u8; 16] = std::array::from_fn(|i| (h(0) * 200. + h(i as i32 + 1) * 55. * h(20)) as u8);
            let span = single.iter().max().unwrap() - single.iter().min().unwrap();
            for (a, b) in read4(&bc4(&single)).iter().zip(&single) {
                assert!(a.abs_diff(*b) <= span / 14 + 1, "{a} {b} of {span}");
            }
            // Stones of one colour in light and shade.
            let base = [h(30) * 160., h(31) * 160., h(32) * 160., h(33) * 160.];
            let four: [[u8; 4]; 16] = std::array::from_fn(|i| {
                let light = h(i as i32 + 40);
                base.map(|v| (v * (0.7 + light * 0.6) + h(i as i32 + 60) * 6.) as u8)
            });
            let off = read7(&bc7(&four)).iter().zip(&four).flat_map(|(a, b)| (0..4).map(move |c| (a[c] as f32 - b[c] as f32).powi(2))).sum::<f32>() / 64.;
            worst = worst.max(off.sqrt());
        }
        assert!(worst < 3.6, "{worst}");
let flat = [9, 80, 200, 255];
        for t in read7(&bc7(&[flat; 16])) {
            assert!((0..4).all(|c| t[c].abs_diff(flat[c]) <= 1), "{t:?}");
        }
    }

    #[test]
    fn distance_makes_uneven_ground_rough() {
        let n = 8;
        let feel: Vec<u8> = (0..n * n).flat_map(|k| if (k + k / n) % 2 == 0 { [200, 128, 40, 255] } else { [55, 128, 40, 255] }).collect();
        let layer = DetailLayer { look: vec![128; n * n * 4], feel, relief: 1., mean: [0.2; 3], rough: 0.2 };
        let levels = levels_of(&layer, n);
        assert_eq!(levels.len(), 2);
        assert!(levels[1].2[0][0].abs() < 0.01);
        assert!(levels[1].2[0][2] > 0.6, "{}", levels[1].2[0][2]);
    }
}
