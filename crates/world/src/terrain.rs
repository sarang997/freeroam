//! The collision surface that physics, wheels and the drawn mesh share.
use std::fmt::Write;

use crate::surfaces::SURFACES;
use crate::types::GameMap;

/// The part of a map that heights need, for those who have a grid but no map yet.
#[derive(Clone, Copy)]
pub struct Grid<'a> {
    pub size: f64,
    pub cell_size: f64,
    pub cells: usize,
    pub heights: &'a [f32],
}

impl Grid<'_> {
    /// See [`height_at`].
    #[inline]
    pub fn height_at(&self, x: f64, z: f64) -> f64 {
        let gx = (x + self.size / 2.0) / self.cell_size;
        let gz = (z + self.size / 2.0) / self.cell_size;
        let last = self.cells as f64 - 1.0;
        let ix = gx.floor().max(0.0).min(last);
        let iz = gz.floor().max(0.0).min(last);
        let fx = (gx - ix).clamp(0.0, 1.0);
        let fz = (gz - iz).clamp(0.0, 1.0);
        let stride = self.cells + 1;
        let at = iz as usize * stride + ix as usize;
        let h = |k: usize| f64::from(self.heights[k]);
        let (h10, h01) = (h(at + 1), h(at + stride));
        if fx + fz <= 1.0 {
            let h00 = h(at);
            return h00 + (h10 - h00) * fx + (h01 - h00) * fz;
        }
        let h11 = h(at + stride + 1);
        h11 + (h01 - h11) * (1.0 - fx) + (h10 - h11) * (1.0 - fz)
    }
}

/// Exact height of the collision surface, including triangle interiors. Each cell is split along the diagonal from
/// (x+1, z) to (x, z+1), matching both Rapier's heightfield and the render mesh.
#[inline]
pub fn height_at(map: &GameMap, x: f64, z: f64) -> f64 {
    map.grid().height_at(x, z)
}

/// Fingerprint of every height, plus the surfaces sampled across the map. Peers whose ground differs must not share a
/// simulation. It reads the whole map each time, so keep the result.
pub fn terrain_checksum(map: &GameMap) -> String {
    let step = |h: u32, v: u32| (h ^ v).wrapping_mul(0x0100_0193);
    let mut h = 0x811c_9dc5_u32;
    for v in &map.heights {
        h = step(h, v.to_bits());
    }
    let (from, to, by) = (1.0 - map.size / 2.0, map.size / 2.0, map.size / 128.0);
    let mut z = from;
    while z < to {
        let mut x = from;
        while x < to {
            h = step(h, map.surface_at(x, z) as u32);
            x += by;
        }
        z += by;
    }
    for c in rules_as_json(map.props.len()).bytes() {
        h = step(h, u32::from(c));
    }
    format!("{h:08x}")
}

/// `JSON.stringify([SURFACES, props])`, because the original hashes that text.
fn rules_as_json(props: usize) -> String {
    let mut out = String::from("[{");
    for (i, s) in SURFACES.iter().enumerate() {
        let comma = if i > 0 { "," } else { "" };
        let _ = write!(
            out,
            "{comma}\"{i}\":{{\"name\":\"{}\",\"grip\":{},\"slideGrip\":{},\"peakSlip\":{},\"peakAngle\":{},\"rollingResistance\":{},\"plough\":{},\"sink\":{}}}",
            s.name, s.grip, s.slide_grip, s.peak_slip, s.peak_angle, s.rolling_resistance, s.plough, s.sink,
        );
    }
    let _ = write!(out, "}},{props}]");
    out
}
