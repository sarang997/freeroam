//! Drivable lines across a map.
use crate::types::Xz;

/// A drivable line across the map, sampled at even spacing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trail {
    pub name: String,
    pub count: usize,
    /// Metres between samples.
    pub step: f64,
    pub length: f64,
    pub x: Vec<f64>,
    pub z: Vec<f64>,
    /// Road surface height.
    pub y: Vec<f64>,
    /// Half the width of the running surface.
    pub half: Vec<f64>,
}

/// Only +, -, *, / and sqrt are used here and in the valley. Every machine rounds those identically, unlike sine or pow, so
/// everybody builds exactly the same ground.
#[inline]
pub fn distance(ax: f64, az: f64, bx: f64, bz: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (az - bz) * (az - bz)).sqrt()
}

/// Resamples a centripetal Catmull-Rom curve, which cannot loop or overshoot between control points. `step` is 1 in the
/// original unless it says otherwise.
pub fn lay_trail(name: &str, points: &[[f64; 2]], half_width: f64, step: f64) -> Trail {
    let n = points.len();
    let at = |i: isize| -> [f64; 2] {
        if i < 0 {
            return [2.0 * points[0][0] - points[1][0], 2.0 * points[0][1] - points[1][1]];
        }
        let i = i as usize;
        if i >= n {
            return [2.0 * points[n - 1][0] - points[n - 2][0], 2.0 * points[n - 1][1] - points[n - 2][1]];
        }
        points[i]
    };
    let knot = |a: [f64; 2], b: [f64; 2]| distance(a[0], a[1], b[0], b[1]).sqrt();
    let mut fine: Vec<[f64; 2]> = Vec::with_capacity(n * 64 + 1);
    for i in 0..n as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let t1 = knot(p0, p1);
        let t2 = t1 + knot(p1, p2);
        let t3 = t2 + knot(p2, p3);
        for k in 0..64 {
            let t = t1 + ((t2 - t1) * f64::from(k)) / 64.0;
            let axis = |c: usize| {
                let a1 = (p0[c] * (t1 - t) + p1[c] * t) / t1;
                let a2 = (p1[c] * (t2 - t) + p2[c] * (t - t1)) / (t2 - t1);
                let a3 = (p2[c] * (t3 - t) + p3[c] * (t - t2)) / (t3 - t2);
                let b1 = (a1 * (t2 - t) + a2 * t) / t2;
                let b2 = (a2 * (t3 - t) + a3 * (t - t1)) / (t3 - t1);
                (b1 * (t2 - t) + b2 * (t - t1)) / (t2 - t1)
            };
            fine.push([axis(0), axis(1)]);
        }
    }
    fine.push(points[n - 1]);

    let (mut xs, mut zs) = (vec![fine[0][0]], vec![fine[0][1]]);
    let mut carried = 0.0;
    for pair in fine.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let run = distance(a[0], a[1], b[0], b[1]);
        let mut along = step - carried;
        while along <= run {
            xs.push(a[0] + ((b[0] - a[0]) * along) / run);
            zs.push(a[1] + ((b[1] - a[1]) * along) / run);
            along += step;
        }
        carried = run - (along - step);
    }
    let count = xs.len();
    Trail { name: name.to_owned(), count, step, length: (count - 1) as f64 * step, x: xs, z: zs, y: vec![0.0; count], half: vec![half_width; count] }
}

/// Moving average over `reach` samples either side, repeated for a bell-shaped window. The original does 3 passes unless
/// it says otherwise.
pub fn smooth(values: &mut [f64], reach: usize, passes: usize) {
    let n = values.len();
    let mut sums = vec![0.0; n + 1];
    for _ in 0..passes {
        for i in 0..n {
            sums[i + 1] = sums[i] + values[i];
        }
        for (i, v) in values.iter_mut().enumerate() {
            let r = reach.min(i).min(n - 1 - i);
            *v = (sums[i + r + 1] - sums[i - r]) / (2 * r + 1) as f64;
        }
    }
}

/// Holds the climb between neighbours to `rise` metres by cutting crests and filling dips equally. The ends keep their height.
pub fn limit_climb(y: &mut [f64], rise: impl Fn(usize) -> f64) {
    let n = y.len();
    if n == 0 {
        return;
    }
    let mut from_start = vec![0.0; n];
    let mut from_end = vec![0.0; n];
    for i in 1..n {
        from_start[i] = from_start[i - 1] + rise(i);
    }
    for i in (0..n - 1).rev() {
        from_end[i] = from_end[i + 1] + rise(i + 1);
    }
    // Only heights that can still reach both ends are allowed.
    let mut low: Vec<f64> = (0..n)
        .map(|i| {
            let floor = (y[0] - from_start[i]).max(y[n - 1] - from_end[i]);
            let ceiling = (y[0] + from_start[i]).min(y[n - 1] + from_end[i]);
            y[i].max(floor).min(ceiling)
        })
        .collect();
    let mut high = low.clone();
    for i in 1..n {
        low[i] = low[i].min(low[i - 1] + rise(i));
        high[i] = high[i].max(high[i - 1] - rise(i));
    }
    for i in (0..n - 1).rev() {
        low[i] = low[i].min(low[i + 1] + rise(i + 1));
        high[i] = high[i].max(high[i + 1] - rise(i + 1));
    }
    for i in 0..n {
        y[i] = (low[i] + high[i]) / 2.0;
    }
}

/// Index of the sample closest to a point.
pub fn nearest_sample(trail: &Trail, x: f64, z: f64) -> usize {
    let mut best = 0;
    let mut least = f64::INFINITY;
    for (i, (tx, tz)) in trail.x.iter().zip(&trail.z).enumerate() {
        let d = (tx - x) * (tx - x) + (tz - z) * (tz - z);
        if d < least {
            least = d;
            best = i;
        }
    }
    best
}

/// Unit direction of travel at a sample.
pub fn heading_at(trail: &Trail, i: usize) -> Xz {
    let a = i.saturating_sub(2);
    let b = (i + 2).min(trail.count - 1);
    let d = distance(trail.x[a], trail.z[a], trail.x[b], trail.z[b]);
    Xz::new((trail.x[b] - trail.x[a]) / d, (trail.z[b] - trail.z[a]) / d)
}
