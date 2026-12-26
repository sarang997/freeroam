//! Value noise along whole rows of samples. Neighbours share the corners that they lie between, so each corner is hashed
//! once for a row of cells, and the rows between two corners cost a single blend for each sample. The numbers are the
//! same as those of `value_noise`, to the last bit.
use world::noise::{hash2, lerp};

/// One pattern on an even grid, a row at a time.
pub struct Rows {
    scale: f64,
    seed: i32,
    /// Corner to the left of each sample, and how far the sample has gone to the next one.
    columns: Vec<(i32, f64)>,
    /// Row of corners above the samples that `near` belongs to. `far` belongs to the one below.
    row: Option<i32>,
    near: Vec<f64>,
    far: Vec<f64>,
    pub out: Vec<f64>,
}

impl Rows {
    pub const fn new(scale: f64, seed: i32) -> Self {
        Self { scale, seed, columns: Vec::new(), row: None, near: Vec::new(), far: Vec::new(), out: Vec::new() }
    }

    /// Places the grid: `count` samples from `x0` on, `step` metres apart.
    pub fn aim(&mut self, x0: f64, step: f64, count: usize) {
        self.columns.clear();
        self.columns.extend((0..count).map(|i| {
            let x = (x0 + i as f64 * step) * self.scale;
            let whole = x.floor();
            let f = x - whole;
            (whole as i32, f * f * (3.0 - 2.0 * f))
        }));
        self.row = None;
        for v in [&mut self.near, &mut self.far, &mut self.out] {
            v.resize(count, 0.0);
        }
    }

    fn hash(&self, row: i32, into: &mut [f64]) {
        let (mut at, mut a, mut b) = (i32::MIN, 0.0, 0.0);
        for (&(i, u), v) in self.columns.iter().zip(into) {
            if i != at {
                a = if at != i32::MIN && i == at + 1 { b } else { hash2(i, row, self.seed) };
                b = hash2(i + 1, row, self.seed);
                at = i;
            }
            *v = lerp(a, b, u);
        }
    }

    /// Works out the row at `z`, and leaves it in `out`.
    pub fn go(&mut self, z: f64) {
        let z = z * self.scale;
        let whole = z.floor();
        let f = z - whole;
        let u = f * f * (3.0 - 2.0 * f);
        let row = whole as i32;
        if self.row != Some(row) {
            let (mut near, mut far) = (std::mem::take(&mut self.near), std::mem::take(&mut self.far));
            if self.row == Some(row - 1) {
                std::mem::swap(&mut near, &mut far);
            } else {
                self.hash(row, &mut near);
            }
            self.hash(row + 1, &mut far);
            (self.near, self.far, self.row) = (near, far, Some(row));
        }
        for ((v, a), b) in self.out.iter_mut().zip(&self.near).zip(&self.far) {
            *v = lerp(*a, *b, u);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::noise::value_noise;

    #[test]
    fn rows_equal_single_samples() {
        for (scale, step) in [(0.0061, 0.5), (0.19, 0.5), (0.31, 4.), (0.071, 64.)] {
            let mut rows = Rows::new(scale, 77);
            rows.aim(-1234.5, step, 50);
            // Rows may also be left out, or go back.
            for j in [0, 1, 2, 3, 4, 9, 10, 40, 41, 3] {
                let z = 88.25 + j as f64 * step;
                rows.go(z);
                for (i, v) in rows.out.iter().enumerate() {
                    assert_eq!(*v, value_noise((-1234.5 + i as f64 * step) * scale, z * scale, 77));
                }
            }
        }
    }
}
