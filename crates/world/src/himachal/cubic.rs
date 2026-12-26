//! Smooth heights between the samples of a grid.

/// Weights of the four samples around a place that lies `f` of the way from the second to the third.
#[inline(always)]
pub(crate) fn weights(f: f64) -> [f64; 4] {
    let f2 = f * f;
    let f3 = f2 * f;
    [-0.5 * f + f2 - 0.5 * f3, 1.0 - 2.5 * f2 + 1.5 * f3, 0.5 * f + 2.0 * f2 - 1.5 * f3, -0.5 * f2 + 0.5 * f3]
}

/// Smooth height between the samples of a grid, passing exactly through each one. It uses only sums and products, so every
/// machine agrees.
pub fn cubic(values: &[f32], width: usize, height: usize, u: f64, v: f64) -> f64 {
    let i = u.floor().max(0.0).min(width as f64 - 2.0);
    let j = v.floor().max(0.0).min(height as f64 - 2.0);
    let a = weights((u - i).clamp(0.0, 1.0));
    let b = weights((v - j).clamp(0.0, 1.0));
    let (i, j) = (i as usize, j as usize);
    let across = [i.saturating_sub(1), i, i + 1, (i + 2).min(width - 1)];
    let row = |j: usize| {
        let line = &values[j * width..(j + 1) * width];
        let h = across.map(|i| f64::from(line[i]));
        h[0] * a[0] + h[1] * a[1] + h[2] * a[2] + h[3] * a[3]
    };
    row(j.saturating_sub(1)) * b[0] + row(j) * b[1] + row(j + 1) * b[2] + row((j + 2).min(height - 1)) * b[3]
}
