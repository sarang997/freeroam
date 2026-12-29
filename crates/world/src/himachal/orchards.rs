//! Family plots on the gentle slopes around the villages: apple trees in loose rows along the hillside, old mixed gardens,
//! hay meadows and corners that have gone wild, with hedges in between.
use super::land::Land;
use crate::noise::{hash2, value_noise};

/// Metres between the middles of plots, before each is moved about.
const PLOT: f64 = 54.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    /// Apple trees in rows, more or less.
    Rows,
    /// Old trees of several kinds, each where it came up.
    Garden,
    /// Grass for hay, with a tree here and there.
    Meadow,
    /// Left to the woods.
    Wild,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Plot {
    i: i32,
    j: i32,
    pub x: f64,
    pub z: f64,
    pub usage: Use,
}

impl Plot {
    fn of(i: i32, j: i32) -> Self {
        let r = hash2(i, j, 743);
        let usage = if r < 0.42 { Use::Rows } else if r < 0.66 { Use::Garden } else if r < 0.84 { Use::Meadow } else { Use::Wild };
        Self { i, j, x: (f64::from(i) + 0.1 + hash2(i, j, 741) * 0.8) * PLOT, z: (f64::from(j) + 0.1 + hash2(i, j, 742) * 0.8) * PLOT, usage }
    }

    /// The plot around a place, and metres from there to the hedge.
    pub fn at(x: f64, z: f64) -> (Self, f64) {
        // Borders wander, as the walls and paths between them do.
        let (wx, wz) = (x + (value_noise(x * 0.06, z * 0.06, 744) - 0.5) * 12.0, z + (value_noise(x * 0.06, z * 0.06, 745) - 0.5) * 12.0);
        let (ci, cj) = ((wx / PLOT).floor() as i32, (wz / PLOT).floor() as i32);
        let mut near = (f64::MAX, Self::of(ci, cj));
        let mut second = f64::MAX;
        for j in cj - 1..=cj + 1 {
            for i in ci - 1..=ci + 1 {
                let p = Self::of(i, j);
                let d = (wx - p.x).hypot(wz - p.z);
                if d < near.0 {
                    second = near.0;
                    near = (d, p);
                } else if d < second {
                    second = d;
                }
            }
        }
        (near.1, (second - near.0) / 2.0)
    }

    fn luck(&self, salt: i32) -> f64 {
        hash2(self.i, self.j, salt)
    }

    /// Whether its trees are in blossom. The others have come into leaf already.
    pub fn blooms(&self) -> bool {
        self.luck(746) < 0.13
    }

    /// How tall its trees are, as a share of the usual: planted lately or long ago.
    pub fn age(&self) -> f64 {
        0.68 + self.luck(747) * 0.5
    }
}

/// One tree of a row.
pub(super) struct Tree {
    pub x: f64,
    pub z: f64,
    pub plot: Plot,
    /// A number of its own, for whatever chance decides about it.
    pub i: i32,
    pub j: i32,
}

/// The trees in rows on a square of the world. Every tree is found by exactly one square, whatever its size.
pub(super) fn rows_on(land: &Land, x0: f64, z0: f64, side: f64, mut put: impl FnMut(&Tree)) {
    let (i0, j0) = ((x0 / PLOT).floor() as i32 - 1, (z0 / PLOT).floor() as i32 - 1);
    let count = (side / PLOT).ceil() as i32 + 3;
    for j in j0..j0 + count {
        for i in i0..i0 + count {
            let plot = Plot::of(i, j);
            // What matters is only whether there may be any at all. Each tree looks at the ground under it later.
            if plot.usage != Use::Rows || land.settled(plot.x, plot.z) < -1.6 {
                continue;
            }
            // Rows follow the hillside.
            let h = |dx: f64, dz: f64| land.height_at(plot.x + dx, plot.z + dz, &[]);
            let (gx, gz) = (h(16.0, 0.0) - h(-16.0, 0.0), h(0.0, 16.0) - h(0.0, -16.0));
            let across = gx.atan2(gz) + (plot.luck(748) - 0.5) * 0.5;
            let (sin, cos) = across.sin_cos();
            let (apart, between) = (5.3 + plot.luck(749) * 1.6, 6.2 + plot.luck(750) * 2.2);
            let reach = (PLOT / between).ceil() as i32;
            for row in -reach..=reach {
                for n in -reach - 2..=reach + 2 {
                    let salt = i.wrapping_mul(131).wrapping_add(j.wrapping_mul(977)).wrapping_add(row * 64);
                    // Some have died, and nobody has planted others yet.
                    if hash2(n, salt, 751) < 0.2 {
                        continue;
                    }
                    let (a, b) = (hash2(n, salt, 752) - 0.5, hash2(n, salt, 753) - 0.5);
                    let along = (f64::from(n) + f64::from(row) * 0.37 + a * 0.62) * apart;
                    // Rows bend with the ground and are never quite even.
                    let up = (f64::from(row) + b * 0.46) * between + (value_noise(along * 0.045 + plot.x, f64::from(row) * 0.4 + plot.z, 754) - 0.5) * 9.0;
                    let (x, z) = (plot.x + along * cos + up * sin, plot.z - along * sin + up * cos);
                    if x < x0 || z < z0 || x >= x0 + side || z >= z0 + side {
                        continue;
                    }
                    let (own, edge) = Plot::at(x, z);
                    if (own.i, own.j) == (i, j) && edge > 1.8 {
                        put(&Tree { x, z, plot, i: n, j: salt });
                    }
                }
            }
        }
    }
}
