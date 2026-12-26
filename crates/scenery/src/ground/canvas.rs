//! A square of ground that repeats in both directions, built up from noise, stones, blades and cracks. Heights are in
//! metres, so slopes and shadows come out as they would in nature.
use std::f32::consts::{PI, TAU};
use world::noise::hash2;

pub type Rgb = [f32; 3];

/// One number for each texel, by row and then column. The last texel of a row is a neighbour of its first.
pub type Plane = Vec<f32>;

pub fn hash(i: i32, k: i32, seed: i32) -> f32 {
    hash2(i, k, seed) as f32
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

pub fn scale(a: Rgb, k: f32) -> Rgb {
    a.map(|v| v * k)
}

pub fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Gradient noise from about −1 to 1 that repeats after `period` cells, which is also the width of the canvas.
pub fn noise(n: usize, period: usize, seed: i32) -> Plane {
    let turn: Vec<[f32; 2]> = (0..period * period)
        .map(|k| {
            let (s, c) = (hash((k % period) as i32, (k / period) as i32, seed) * TAU).sin_cos();
            [c, s]
        })
        .collect();
    let columns: Vec<(usize, usize, f32, f32)> = (0..n)
        .map(|x| {
            let u = (x as f32 + 0.5) * period as f32 / n as f32;
            let f = u.fract();
            let i = u as usize % period;
            (i, (i + 1) % period, f, f * f * f * (f * (f * 6. - 15.) + 10.))
        })
        .collect();
    let mut out = Vec::with_capacity(n * n);
    for &(j, below, g, gs) in &columns {
        let (top, low) = (&turn[j * period..][..period], &turn[below * period..][..period]);
        for &(i, right, f, fs) in &columns {
            let a = top[i][0] * f + top[i][1] * g;
            let b = top[right][0] * (f - 1.) + top[right][1] * g;
            let c = low[i][0] * f + low[i][1] * (g - 1.);
            let d = low[right][0] * (f - 1.) + low[right][1] * (g - 1.);
            out.push(mix(mix(a, b, fs), mix(c, d, fs), gs) * 1.5);
        }
    }
    out
}

/// Layers of noise, each twice as fine as the one before and `gain` times as strong. About −1 to 1.
pub fn octaves(n: usize, period: usize, count: usize, gain: f32, seed: i32) -> Plane {
    layered(n, period, count, gain, seed, |v| v)
}

/// The same with sharp crests, from 0 to 1.
pub fn ridges(n: usize, period: usize, count: usize, gain: f32, seed: i32) -> Plane {
    layered(n, period, count, gain, seed, |v| (1. - v.abs() * 1.25).max(0.).powi(2))
}

fn layered(n: usize, period: usize, count: usize, gain: f32, seed: i32, shape: impl Fn(f32) -> f32) -> Plane {
    let mut out = vec![0.; n * n];
    let (mut strength, mut total) = (1., 0.);
    for o in 0..count {
        let cells = period << o;
        if cells * 2 > n {
            break;
        }
        for (v, w) in out.iter_mut().zip(noise(n, cells, seed + o as i32)) {
            *v += shape(w) * strength;
        }
        total += strength;
        strength *= gain;
    }
    out.iter_mut().for_each(|v| *v /= total);
    out
}

/// Distance to the border between two irregular cells, in cells, and a number for the cell.
pub fn cells(n: usize, count: usize, seed: i32, bend: &[f32], by: f32) -> Vec<(f32, f32)> {
    let points: Vec<[f32; 2]> = (0..count * count)
        .map(|k| {
            let (a, b) = ((k % count) as i32, (k / count) as i32);
            [0.12 + hash(a, b, seed) * 0.76, 0.12 + hash(a, b, seed + 1) * 0.76]
        })
        .collect();
    let around = |v: i32| v.rem_euclid(count as i32) as usize;
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let k = y * n + x;
            let u = (x as f32 + 0.5) / n as f32 * count as f32 + bend[k] * by;
            let v = (y as f32 + 0.5) / n as f32 * count as f32 + bend[(k + n * n / 2 + n / 3) % (n * n)] * by;
            let (iu, iv) = (u.floor() as i32, v.floor() as i32);
            let mut near = [(9f32, 0f32, 0f32, 0f32); 2];
            for b in iv - 1..=iv + 1 {
                for a in iu - 1..=iu + 1 {
                    let id = around(b) * count + around(a);
                    let [px, py] = points[id];
                    let (dx, dy) = (u - a as f32 - px, v - b as f32 - py);
                    let found = (dx * dx + dy * dy, dx, dy, id as f32);
                    if found.0 < near[0].0 {
                        near = [found, near[0]];
                    } else if found.0 < near[1].0 {
                        near[1] = found;
                    }
                }
            }
            // The border is the line halfway between the two nearest points.
            let (mx, my) = (near[0].1 - near[1].1, near[0].2 - near[1].2);
            let apart = (mx * mx + my * my).sqrt().max(1e-4);
            out.push(((near[1].0 - near[0].0) / (2. * apart), hash(near[0].3 as i32, 7, seed + 2)));
        }
    }
    out
}

/// Averages over a square of 2·reach + 1 texels.
pub fn blurred(values: &[f32], n: usize, reach: usize) -> Plane {
    let mut wide = vec![0.; n * n];
    let width = 1. / (reach * 2 + 1) as f32;
    for y in 0..n {
        let row = &values[y * n..][..n];
        let mut sum: f64 = (0..=reach * 2).map(|i| row[(i + n - reach) % n] as f64).sum();
        for x in 0..n {
            wide[y * n + x] = sum as f32 * width;
            sum += (row[(x + reach + 1) % n] - row[(x + n - reach) % n]) as f64;
        }
    }
    let mut out = vec![0.; n * n];
    let mut sums = vec![0f64; n];
    for i in 0..=reach * 2 {
        let row = &wide[(i + n - reach) % n * n..][..n];
        sums.iter_mut().zip(row).for_each(|(s, v)| *s += *v as f64);
    }
    for y in 0..n {
        let (add, drop) = ((y + reach + 1) % n * n, (y + n - reach) % n * n);
        for x in 0..n {
            out[y * n + x] = sums[x] as f32 * width;
            sums[x] += (wide[add + x] - wide[drop + x]) as f64;
        }
    }
    out
}

/// The shape of one stone.
#[derive(Clone, Copy)]
pub struct Stone {
    /// Middle and radius in metres.
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// Height above the ground around it, as a share of its radius.
    pub tall: f32,
    /// 0 for a pebble that a river has rolled, and 1 for a splinter.
    pub sharp: f32,
    pub tint: Rgb,
    pub rough: f32,
    pub seed: i32,
}

/// Ground being built up.
pub struct Canvas {
    pub n: usize,
    /// Metres that one texel covers.
    pub texel: f32,
    pub height: Plane,
    pub albedo: Vec<Rgb>,
    pub rough: Plane,
}

impl Canvas {
    pub fn new(n: usize, metres: f32) -> Self {
        Self { n, texel: metres / n as f32, height: vec![0.; n * n], albedo: vec![[0.; 3]; n * n], rough: vec![0.9; n * n] }
    }

    pub fn metres(&self) -> f32 {
        self.texel * self.n as f32
    }

    pub fn each(&mut self, mut f: impl FnMut(usize, &mut f32, &mut Rgb, &mut f32)) {
        for k in 0..self.n * self.n {
            f(k, &mut self.height[k], &mut self.albedo[k], &mut self.rough[k]);
        }
    }

    fn at(&self, x: i32, y: i32) -> usize {
        let n = self.n as i32;
        (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize
    }

    /// Lays a stone on whatever is there already.
    pub fn put(&mut self, s: &Stone) {
        let r = s.radius / self.texel;
        if r < 0.6 {
            return;
        }
        let (cx, cy) = (s.x / self.texel, s.y / self.texel);
        let h = |k: i32| hash(s.seed, k, 977);
        let (sin, cos) = (h(0) * TAU).sin_cos();
        let narrow = mix(0.62, 0.97, h(1));
        let ground = self.height[self.at(cx as i32, cy as i32)];
        let tall = s.tall * s.radius;
        // Splinters are what is left between a few planes, and most of them face sideways.
        let count = 5 + (h(2) * 4.) as usize;
        let mut planes = [[0f32; 4]; 12];
        for (k, p) in planes.iter_mut().enumerate().take(count) {
            let i = 10 + k as i32 * 3;
            let (ps, pc) = ((k as f32 + h(i) * 0.75) / count as f32 * TAU).sin_cos();
            let lean = mix(0.7, 3.2, h(i + 1)) * mix(0.8, 1.2, s.tall);
            *p = [pc * lean, ps * lean, mix(0.72, 1., h(i + 2)) * lean, 1.];
        }
        for (k, p) in planes.iter_mut().enumerate().skip(count).take(3) {
            let i = 60 + k as i32 * 3;
            *p = [(h(i) - 0.5) * 0.8 * s.tall, (h(i + 1) - 0.5) * 0.8 * s.tall, mix(0.75, 1.1, h(i + 2)) * s.tall, 1.];
        }
        let planes = &planes[..count + 3];
        let edge = (r * 1.45).ceil() as i32;
        let (px, py) = (cx.floor() as i32, cy.floor() as i32);
        let (fx, fy) = (cx - px as f32, cy - py as f32);
        let bump = |a: f32, b: f32| ((a * 5.3 + h(80) * 9.).sin() + (b * 4.7 + h(81) * 9.).sin() + ((a - b) * 8.1 + h(82) * 9.).sin()) * 0.33;
        for y in -edge..=edge {
            for x in -edge..=edge {
                let (dx, dy) = ((x as f32 - fx) / r, (y as f32 - fy) / r);
                let (a, b) = (dx * cos + dy * sin, (dy * cos - dx * sin) / narrow);
                let d2 = a * a + b * b;
                if d2 > 2.1 {
                    continue;
                }
                let uneven = bump(a, b);
                let round = 1. - d2 * (1. + uneven * 0.12);
                let round = if round > 0. { round.powf(0.5) * s.tall * (1. + uneven * 0.06) } else { round * 2. };
                let split = planes.iter().fold(f32::MAX, |least, p| least.min(p[2] - p[0] * a - p[1] * b)) + uneven * 0.035;
                let top = mix(round, split, s.sharp) * s.radius;
                if top <= 0. {
                    continue;
                }
                let k = self.at(px + x, py + y);
                let level = ground + top - tall * 0.3;
                if level <= self.height[k] {
                    continue;
                }
                self.height[k] = level;
                // Edges are knocked lighter, and faces differ a little.
                let shade = 0.93 + 0.12 * (top / tall.max(1e-5)).min(1.) + uneven * 0.05;
                self.albedo[k] = scale(s.tint, shade);
                self.rough[k] = s.rough;
            }
        }
    }

    /// Draws a blade, a needle or a twig that lies on the ground, bent like a bow, rising from its foot to its tip.
    #[allow(clippy::too_many_arguments)]
    pub fn blade(&mut self, x: f32, y: f32, angle: f32, long: f32, wide: f32, bend: f32, foot: f32, tip: f32, tint: Rgb, rough: f32, round: bool) {
        let steps = (long / self.texel).ceil().max(2.) as i32;
        let (sin, cos) = angle.sin_cos();
        let half = (wide / self.texel * 0.5).max(0.5);
        let reach = half.ceil() as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let on = t * long;
            let off = bend * long * t * t;
            let (px, py) = ((x + cos * on - sin * off) / self.texel, (y + sin * on + cos * off) / self.texel);
            let taper = if round { 1. } else { 1. - t * t * 0.75 };
            let up = mix(foot, tip, t);
            for q in -reach..=reach {
                let across = q as f32 / (half * taper).max(0.5);
                if across.abs() > 1. {
                    continue;
                }
                let k = self.at((px - sin * q as f32).floor() as i32, (py + cos * q as f32).floor() as i32);
                let level = up + if round { (1. - across * across).sqrt() * wide * 0.5 } else { -across.abs() * wide * 0.2 };
                if level < self.height[k] {
                    continue;
                }
                self.height[k] = level;
                // Leaves catch light on one half and are paler toward their tips.
                self.albedo[k] = scale(tint, (0.86 + 0.24 * t) * (1. + across * 0.1));
                self.rough[k] = rough;
            }
        }
    }

    /// A fallen leaf, folded a little along its middle. `narrow` is its width as a share of its length.
    #[allow(clippy::too_many_arguments)]
    pub fn leaf(&mut self, x: f32, y: f32, angle: f32, long: f32, narrow: f32, up: f32, tint: Rgb, rough: f32) {
        let (sin, cos) = angle.sin_cos();
        let reach = (long * 0.55 / self.texel).ceil() as i32;
        let (px, py) = ((x / self.texel).floor() as i32, (y / self.texel).floor() as i32);
        for j in -reach..=reach {
            for i in -reach..=reach {
                let (dx, dy) = (i as f32 * self.texel, j as f32 * self.texel);
                let (on, off) = ((dx * cos + dy * sin) / (long * 0.5), (dy * cos - dx * sin) / (long * 0.5));
                // Two arcs that meet in a point at either end.
                let rim = (1. - on * on).max(0.) * narrow - off.abs();
                if on.abs() > 1. || rim < 0. {
                    continue;
                }
                let k = self.at(px + i, py + j);
                let level = up + (off.abs() * 0.35 + on * on * 0.1) * long * 0.5;
                if level < self.height[k] {
                    continue;
                }
                self.height[k] = level;
                let vein = if off.abs() < 0.035 { 1.18 } else { 1. };
                self.albedo[k] = scale(tint, vein * (0.94 + off * 0.35 - (1. - (rim * 9.).min(1.)) * 0.18));
                self.rough[k] = rough;
            }
        }
    }

    /// How much sky each texel sees past what stands around it.
    pub fn open(&self) -> Plane {
        let mut hidden = vec![0f32; self.n * self.n];
        for (metres, share) in [(0.006, 0.22), (0.016, 0.5), (0.045, 0.9), (0.12, 1.)] {
            let reach = (metres / self.texel).round() as usize;
            if reach == 0 || reach * 2 >= self.n {
                continue;
            }
            let around = blurred(&blurred(&self.height, self.n, reach), self.n, reach.div_ceil(2));
            for (o, (a, h)) in hidden.iter_mut().zip(around.iter().zip(&self.height)) {
                *o += (a - h).max(0.) / (reach as f32 * self.texel) * share;
            }
        }
        hidden.into_iter().map(|v| 1. / (1. + v * 1.7)).collect()
    }
}

/// Heights from slopes along both axes, by adding up waves. The result repeats, and its average is 0.
pub fn integrate(across: &[f32], down: &[f32], n: usize) -> Plane {
    assert!(n.is_power_of_two());
    // Both are real, so they travel together as one complex picture and are told apart by symmetry.
    let mut both: Vec<[f32; 2]> = across.iter().zip(down).map(|(a, b)| [*a, *b]).collect();
    transform2(&mut both, n, false);
    let mut out = vec![[0f32; 2]; n * n];
    let wave = |i: usize| (if i <= n / 2 { i as f32 } else { i as f32 - n as f32 }) * TAU / n as f32;
    for j in 0..n {
        for i in 0..n {
            let (a, b) = (both[j * n + i], both[(n - j) % n * n + (n - i) % n]);
            // Halves of the sum and difference with the mirrored number are the two spectra.
            let p = [(a[0] + b[0]) * 0.5, (a[1] - b[1]) * 0.5];
            let q = [(a[1] + b[1]) * 0.5, (b[0] - a[0]) * 0.5];
            let (u, v) = (wave(i), wave(j));
            let l = u * u + v * v;
            if l > 0. && i != n / 2 && j != n / 2 {
                out[j * n + i] = [(u * p[1] + v * q[1]) / l, -(u * p[0] + v * q[0]) / l];
            }
        }
    }
    transform2(&mut out, n, true);
    let part = 1. / (n * n) as f32;
    out.into_iter().map(|c| c[0] * part).collect()
}

fn transform2(data: &mut [[f32; 2]], n: usize, back: bool) {
    let twiddles: Vec<[f32; 2]> = (0..n / 2)
        .map(|k| {
            let a = k as f64 * std::f64::consts::TAU / n as f64 * if back { 1. } else { -1. };
            [a.cos() as f32, a.sin() as f32]
        })
        .collect();
    for _ in 0..2 {
        data.chunks_exact_mut(n).for_each(|row| transform(row, &twiddles));
        for y in 0..n {
            for x in 0..y {
                data.swap(y * n + x, x * n + y);
            }
        }
    }
}

fn transform(row: &mut [[f32; 2]], twiddles: &[[f32; 2]]) {
    let n = row.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            row.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        let pace = n / (half * 2);
        for block in row.chunks_exact_mut(half * 2) {
            let (low, high) = block.split_at_mut(half);
            for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let [c, s] = twiddles[k * pace];
                let t = [b[0] * c - b[1] * s, b[0] * s + b[1] * c];
                *b = [a[0] - t[0], a[1] - t[1]];
                *a = [a[0] + t[0], a[1] + t[1]];
            }
        }
        half *= 2;
    }
}

/// An angle that depends on a number.
pub fn turn_of(i: i32, seed: i32) -> f32 {
    hash(i, 3, seed) * PI * 2.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_add_up_to_heights() {
        let n = 64;
        let height = octaves(n, 3, 3, 0.5, 5);
        let mean = height.iter().sum::<f32>() / height.len() as f32;
        let at = |x: usize, y: usize| height[y % n * n + x % n];
        let (mut a, mut b) = (vec![], vec![]);
        for y in 0..n {
            for x in 0..n {
                a.push((at(x + 1, y) - at(x + n - 1, y)) / 2.);
                b.push((at(x, y + 1) - at(x, y + n - 1)) / 2.);
            }
        }
        for (got, want) in integrate(&a, &b, n).iter().zip(&height) {
            assert!((got - want + mean).abs() < 0.06, "{got} and {want}");
        }
    }

    #[test]
    fn everything_repeats() {
        let n = 128;
        let smooth = octaves(n, 4, 2, 0.5, 1);
        // The step across the seam is no larger than steps elsewhere.
        let most = (0..n * n).filter(|k| k % n + 1 < n).map(|k| (smooth[k] - smooth[k + 1]).abs()).fold(0., f32::max);
        for y in 0..n {
            assert!((smooth[y * n] - smooth[y * n + n - 1]).abs() <= most * 1.01);
            assert!((smooth[y] - smooth[(n - 1) * n + y]).abs() <= most * 1.6);
        }
        let flat = blurred(&vec![2.; n * n], n, 7);
        assert!(flat.iter().all(|v| (v - 2.).abs() < 1e-5));
    }
}
