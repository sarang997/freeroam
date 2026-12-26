//! Noise over a whole square of ground.
//!
//! The original hashes the corners around every single sample. Neighbouring samples share most of those corners, so here
//! each corner is hashed once, and the samples look them up. The results are the same to the last bit.
use crate::noise::{hash2, hash_end, hash_seed, hash_x, hash_z, lerp, value_noise};

/// The even grid that a survey samples.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Frame {
    pub x0: f64,
    pub z0: f64,
    pub step: f64,
    pub side: usize,
}

impl Frame {
    #[inline(always)]
    pub fn x(&self, i: usize) -> f64 {
        self.x0 + i as f64 * self.step
    }

    #[inline(always)]
    pub fn z(&self, j: usize) -> f64 {
        self.z0 + j as f64 * self.step
    }
}

/// Beyond this many corners a sample, looking them up would cost more than hashing.
const SPARSE: f64 = 1.5;
const TO_UNIT: f64 = 1.0 / 4_294_967_296.0;

/// Fills `out` with the hashes of a rectangle of corners.
fn hash_all(out: &mut Vec<f64>, x0: i32, z0: i32, across: usize, down: usize, seed: i32) {
    out.clear();
    out.reserve(across * down);
    for j in 0..down as i32 {
        let row = hash_z(z0.wrapping_add(j)) ^ hash_seed(seed);
        out.extend((0..across as i32).map(|i| f64::from(hash_end(hash_x(x0.wrapping_add(i)) ^ row)) * TO_UNIT));
    }
}

/// Smooth value noise at every sample of a frame: `value_noise(x * scale, z * scale, seed)`.
#[derive(Default)]
pub(super) struct Noise {
    frame: Frame,
    scale: f64,
    seed: i32,
    ready: bool,
    direct: bool,
    /// Which corner each column and row starts from, counted from the first, and how far it has gone to the next.
    xs: Vec<(u32, f64)>,
    zs: Vec<(u32, f64)>,
    across: usize,
    corners: Vec<f64>,
}

impl Noise {
    /// Nothing is worked out until somebody asks for the first sample.
    pub fn aim(&mut self, frame: Frame, scale: f64, seed: i32) {
        (self.frame, self.scale, self.seed, self.ready) = (frame, scale, seed, false);
        self.direct = frame.step * scale > SPARSE;
    }

    #[cold]
    fn prepare(&mut self) {
        let Frame { side, .. } = self.frame;
        let along = |out: &mut Vec<(u32, f64)>, at: &dyn Fn(usize) -> f64| -> (i32, usize) {
            out.clear();
            let first = (at(0) * self.scale).floor();
            out.extend((0..side).map(|k| {
                let v = at(k) * self.scale;
                let whole = v.floor();
                let f = v - whole;
                ((whole - first) as u32, f * f * (3.0 - 2.0 * f))
            }));
            (first as i32, out[side - 1].0 as usize + 2)
        };
        let frame = self.frame;
        let (mut xs, mut zs) = (std::mem::take(&mut self.xs), std::mem::take(&mut self.zs));
        let (x0, across) = along(&mut xs, &|i| frame.x(i));
        let (z0, down) = along(&mut zs, &|j| frame.z(j));
        (self.xs, self.zs, self.across) = (xs, zs, across);
        hash_all(&mut self.corners, x0, z0, across, down, self.seed);
        self.ready = true;
    }

    #[inline(always)]
    pub fn at(&mut self, i: usize, j: usize) -> f64 {
        if self.direct {
            return value_noise(self.frame.x(i) * self.scale, self.frame.z(j) * self.scale, self.seed);
        }
        if !self.ready {
            self.prepare();
        }
        let ((a, ux), (b, uz)) = (self.xs[i], self.zs[j]);
        let at = b as usize * self.across + a as usize;
        let (near, far) = (&self.corners[at..at + 2], &self.corners[at + self.across..at + self.across + 2]);
        lerp(lerp(near[0], near[1], ux), lerp(far[0], far[1], ux), uz)
    }
}

/// Height of a furrow from about -1 to 1, and its steepness per cell.
#[derive(Clone, Copy)]
pub(super) struct Furrow {
    pub h: f64,
    pub x: f64,
    pub z: f64,
}

/// Furrows that run along a slope, one or so to a cell. Each cell draws stripes across the slope from a point of its own,
/// and overlapping cells blend, so that furrows start, join and end as they do on real hillsides.
#[derive(Default)]
pub(super) struct Gully {
    frame: Frame,
    scale: f64,
    seed: i32,
    ready: bool,
    direct: bool,
    /// The first of the three cells around each column and row, and how far the sample lies from the edge of each.
    xs: Vec<(u32, [f64; 3])>,
    zs: Vec<(u32, [f64; 3])>,
    across: usize,
    /// Where in each cell its point lies, and where its stripes start.
    px: Vec<f64>,
    pz: Vec<f64>,
    phase: Vec<f64>,
}

impl Gully {
    pub fn aim(&mut self, frame: Frame, scale: f64, seed: i32) {
        (self.frame, self.scale, self.seed, self.ready) = (frame, scale, seed, false);
        self.direct = frame.step * scale > SPARSE;
    }

    #[inline(always)]
    fn edges(v: f64) -> (f64, [f64; 3]) {
        let first = v.floor() - 1.0;
        (first, [v - first - 0.2, v - (first + 1.0) - 0.2, v - (first + 2.0) - 0.2])
    }

    #[cold]
    fn prepare(&mut self) {
        let Self { frame, scale, seed, .. } = *self;
        let along = |out: &mut Vec<(u32, [f64; 3])>, at: &dyn Fn(usize) -> f64| -> (i32, usize) {
            out.clear();
            let from = Self::edges(at(0) * scale).0;
            out.extend((0..frame.side).map(|k| {
                let (first, edges) = Self::edges(at(k) * scale);
                ((first - from) as u32, edges)
            }));
            (from as i32, out[frame.side - 1].0 as usize + 3)
        };
        let (x0, across) = along(&mut self.xs, &|i| frame.x(i));
        let (z0, down) = along(&mut self.zs, &|j| frame.z(j));
        self.across = across;
        hash_all(&mut self.px, x0, z0, across, down, seed);
        hash_all(&mut self.pz, x0, z0, across, down, seed + 40);
        hash_all(&mut self.phase, x0, z0, across, down, seed + 80);
        for v in self.px.iter_mut().chain(&mut self.pz) {
            *v *= 0.6;
        }
        self.ready = true;
    }

    /// The furrow at a sample, on ground that rises by (gx, gz).
    #[inline]
    pub fn at(&mut self, i: usize, j: usize, gx: f64, gz: f64) -> Furrow {
        let (mut px, mut pz, mut phase) = ([0.0_f64; 9], [0.0_f64; 9], [0.0_f64; 9]);
        if self.direct {
            let (a, x) = Self::edges(self.frame.x(i) * self.scale);
            let (b, z) = Self::edges(self.frame.z(j) * self.scale);
            for k in 0..9 {
                let (a, b) = (a as i32 + (k % 3) as i32, b as i32 + (k / 3) as i32);
                px[k] = x[k % 3] - hash2(a, b, self.seed) * 0.6;
                pz[k] = z[k / 3] - hash2(a, b, self.seed + 40) * 0.6;
                phase[k] = hash2(a, b, self.seed + 80);
            }
        } else {
            if !self.ready {
                self.prepare();
            }
            let ((a, x), (b, z)) = (&self.xs[i], &self.zs[j]);
            let from = *b as usize * self.across + *a as usize;
            for r in 0..3 {
                let at = from + r * self.across;
                let (hx, hz, hp) = (&self.px[at..at + 3], &self.pz[at..at + 3], &self.phase[at..at + 3]);
                for c in 0..3 {
                    px[r * 3 + c] = x[c] - hx[c];
                    pz[r * 3 + c] = z[r] - hz[c];
                    phase[r * 3 + c] = hp[c];
                }
            }
        }
        let l = (gx * gx + gz * gz).sqrt() + 1e-6;
        let (sx, sz) = (-gz / l, gx / l);
        let (mut w, mut h, mut d) = ([0.0_f64; 9], [0.0_f64; 9], [0.0_f64; 9]);
        for k in 0..9 {
            let near = 1.0 - (px[k] * px[k] + pz[k] * pz[k]) / 1.44;
            // Cells that are too far away weigh nothing.
            let near = if near > 0.0 { near } else { 0.0 };
            let phase = (px[k] * sx + pz[k] * sz) * 1.15 + phase[k];
            let t = phase - phase.floor();
            let q = t * (1.0 - t);
            // Close to a cosine, but made only of products.
            w[k] = near * near;
            h[k] = w[k] * (1.0 - 32.0 * q * q);
            d[k] = w[k] * -64.0 * q * (1.0 - 2.0 * t);
        }
        // Added up in the order of the original, because the last bits depend on it.
        let (mut sum, mut weights, mut along) = (0.0, 0.0, 0.0);
        for k in 0..9 {
            sum += h[k];
            along += d[k];
            weights += w[k];
        }
        let along = (along / weights) * 1.15;
        Furrow { h: sum / weights, x: along * sx, z: along * sz }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original, word for word.
    fn plain(u: f64, v: f64, gx: f64, gz: f64, seed: i32) -> [f64; 3] {
        let l = (gx * gx + gz * gz).sqrt() + 1e-6;
        let (sx, sz) = (-gz / l, gx / l);
        let (iu, iv) = (u.floor() as i32, v.floor() as i32);
        let (mut sum, mut weights, mut along) = (0.0, 0.0, 0.0);
        for b in iv - 1..=iv + 1 {
            for a in iu - 1..=iu + 1 {
                let px = u - f64::from(a) - 0.2 - hash2(a, b, seed) * 0.6;
                let pz = v - f64::from(b) - 0.2 - hash2(a, b, seed + 40) * 0.6;
                let near = 1.0 - (px * px + pz * pz) / 1.44;
                if near <= 0.0 {
                    continue;
                }
                let w = near * near;
                let phase = (px * sx + pz * sz) * 1.15 + hash2(a, b, seed + 80);
                let t = phase - phase.floor();
                let q = t * (1.0 - t);
                sum += w * (1.0 - 32.0 * q * q);
                along += w * -64.0 * q * (1.0 - 2.0 * t);
                weights += w;
            }
        }
        [sum / weights, (along / weights) * 1.15 * sx, (along / weights) * 1.15 * sz]
    }

    #[test]
    fn looked_up_noise_equals_hashed_noise() {
        for (step, scale) in [(1.0, 0.71), (1.0, 0.0083), (2.0, 0.31), (64.0, 0.131)] {
            let frame = Frame { x0: -4171.0, z0: 903.0, step, side: 37 };
            let (mut noise, mut gully) = (Noise::default(), Gully::default());
            noise.aim(frame, scale, 305);
            gully.aim(frame, scale, 302);
            for j in 0..37 {
                for i in 0..37 {
                    let (u, v) = (frame.x(i) * scale, frame.z(j) * scale);
                    assert_eq!(noise.at(i, j), value_noise(u, v, 305));
                    let g = gully.at(i, j, 0.3, -0.7);
                    assert_eq!([g.h, g.x, g.z], plain(u, v, 0.3, -0.7, 302));
                }
            }
        }
    }
}
