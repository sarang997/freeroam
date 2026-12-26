//! Rain, height and snow.
use crate::noise::{smoothstep, value_noise};

/// Real metres above the sea for a height in the game.
pub const REAL_HEIGHT: f64 = 5.0;

/// 1 in the high deserts of Spiti and Lahaul, which the mountains shelter from rain, and 0 on the green side.
#[inline]
pub fn dryness_at(x: f64, z: f64) -> f64 {
    let divide = -22300.0 + if x > 0.0 { x * 0.72 } else { x * 0.3 };
    smoothstep(-400.0, 1900.0, divide - z)
}

/// How snowy a place is, as the real altitude that it counts as. Snow holds longer on slopes that face north, lies in
/// patches, and slides off cliffs. `north` is the share of the slope that faces north.
pub fn snowiness(y: f64, slope: f64, north: f64, x: f64, z: f64) -> f64 {
    let patchy = (value_noise(x * 0.013, z * 0.013, 401) - 0.5) * 520.0 + (value_noise(x * 0.071, z * 0.071, 402) - 0.5) * 260.0;
    // Little snow crosses the mountains into Spiti.
    y * REAL_HEIGHT + patchy + north * 420.0 - smoothstep(0.95, 1.5, slope) * 1600.0 - dryness_at(x, z) * 1450.0
}

/// Share of the ground that is white where snow stays above `line`, a real altitude.
#[inline]
pub fn snow_cover(snowy: f64, line: f64) -> f64 {
    smoothstep(line - 110.0, line + 170.0, snowy)
}

/// Metres of snow that the ploughs leave standing beside a road. It is deepest on the last climb to the Rohtang Pass.
pub fn drift_beside(x: f64, z: f64, y: f64, along: f64) -> f64 {
    let real = y * REAL_HEIGHT - dryness_at(x, z) * 900.0;
    let uneven = value_noise(along * 0.021, 3.7, 405) * 0.75 + value_noise(along * 0.11, 8.1, 406) * 0.25;
    smoothstep(3380.0, 3800.0, real) * (0.5 + uneven * 4.4)
}
