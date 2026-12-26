//! Roads as the game uses them: the stored line, with everything that follows from its shape.
use std::ops::Deref;
use std::sync::Arc;

use super::climate::{drift_beside, dryness_at, REAL_HEIGHT};
use super::pack::{Built, RiverData, RoadData, RoadKind, ROAD_STEP};
use crate::noise::hash2;
use crate::trail::smooth;

/// Cross-section of each kind of road, in metres from its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadShape {
    pub name: &'static str,
    /// Half the strip between the two carriageways, or 0 where traffic is not divided.
    pub median: f64,
    /// Edge of the tarmac, or of the beaten ground.
    pub paved: f64,
    /// Where the level strip that carries the road ends.
    pub level: f64,
    /// Middle of each lane on the left side, starting from the middle of the road.
    pub lanes: &'static [f64],
    /// Usual speed of a car in metres a second.
    pub pace: f64,
    pub sealed: bool,
}

/// Indexed by `RoadKind as usize`.
pub const ROAD_SHAPES: [RoadShape; 6] = [
    RoadShape { name: "expressway", median: 2.4, paved: 15.2, level: 18.4, lanes: &[4.9, 8.4, 11.9], pace: 25.0, sealed: true },
    RoadShape { name: "four-lane", median: 1.2, paved: 9.9, level: 12.6, lanes: &[3.3, 6.8], pace: 19.5, sealed: true },
    RoadShape { name: "highway", median: 0.0, paved: 3.9, level: 6.7, lanes: &[1.85], pace: 14.0, sealed: true },
    RoadShape { name: "hill road", median: 0.0, paved: 3.05, level: 5.3, lanes: &[1.5], pace: 10.0, sealed: true },
    RoadShape { name: "rough road", median: 0.0, paved: 2.6, level: 4.3, lanes: &[1.25], pace: 6.5, sealed: false },
    RoadShape { name: "track", median: 0.0, paved: 1.75, level: 3.1, lanes: &[0.0], pace: 5.0, sealed: false },
];

impl RoadKind {
    #[inline]
    pub const fn shape(self) -> &'static RoadShape {
        &ROAD_SHAPES[self as usize]
    }
}

/// Metres each side of a road that its earthworks can reach, beyond the level strip.
pub const EARTHWORKS: f64 = 26.0;

/// A road as the game uses it. The stored line is reached through it: `road.x[i]`, `road.kind[i]`, `road.built[i]`.
#[derive(Clone, Debug)]
pub struct RoadLine {
    pub data: Arc<RoadData>,
    pub count: usize,
    pub median: Vec<f32>,
    pub paved: Vec<f32>,
    pub level: Vec<f32>,
    /// Unit direction of travel.
    pub hx: Vec<f32>,
    pub hz: Vec<f32>,
    /// How fast it turns, in radians a metre. Positive turns left.
    pub bend: Vec<f32>,
    /// Rise per metre toward the left edge, so that bends lean inward.
    pub bank: Vec<f32>,
    /// 0 on level land, where earthworks are gentle, and 1 on hillsides, where they are walls.
    pub steep: Vec<f32>,
    /// Metres that the land lies below the road a little way out on its left and right. Negative where the hill rises.
    pub fall_left: Vec<f32>,
    pub fall_right: Vec<f32>,
    /// Extra metres of level ground at lay-bys: on the left where positive, and on the right where negative.
    pub lay: Vec<f32>,
    pub lays: Vec<LayBy>,
    /// Metres of ploughed snow standing on both sides.
    pub drift: Vec<f32>,
}

impl Deref for RoadLine {
    type Target = RoadData;
    #[inline]
    fn deref(&self) -> &RoadData {
        &self.data
    }
}

impl RoadLine {
    /// `fall_left` for side 1 and `fall_right` for side -1.
    #[inline]
    pub fn fall(&self, side: i32) -> &[f32] {
        if side > 0 { &self.fall_left } else { &self.fall_right }
    }

    /// Whether every sample from `from` to `to` exists and is in the open.
    pub(crate) fn open(&self, from: i64, to: i64) -> bool {
        from >= 0 && to < self.count as i64 && self.built[from as usize..=to as usize].iter().all(|&b| b == Built::Open)
    }
}

/// What people have made of a wide place beside the road.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayUse {
    Dhaba,
    Stall,
    Shrine,
    Shelter,
    View,
    Yard,
    Chorten,
}

impl LayUse {
    const fn width(self) -> f64 {
        match self {
            Self::Dhaba => 12.0,
            Self::Stall => 6.0,
            Self::Shrine => 9.0,
            Self::Shelter => 5.0,
            Self::View => 5.5,
            Self::Yard => 7.0,
            Self::Chorten => 8.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayBy {
    pub from: usize,
    pub mid: usize,
    pub to: usize,
    /// 1 on the left and -1 on the right.
    pub side: i32,
    pub wide: f64,
    /// `use` in the original, which is a word of the language here.
    pub use_: LayUse,
    pub seed: i32,
}

/// Samples in which there is at most one lay-by.
const LAY_SLOT: usize = 190;
/// Which uses are common on the green side of the mountains, and which in the high deserts.
const GREEN_USES: [(LayUse, f64); 6] = [(LayUse::Stall, 0.3), (LayUse::View, 0.2), (LayUse::Shelter, 0.12), (LayUse::Shrine, 0.13), (LayUse::Dhaba, 0.13), (LayUse::Yard, 0.12)];
const DRY_USES: [(LayUse, f64); 4] = [(LayUse::Chorten, 0.42), (LayUse::View, 0.32), (LayUse::Stall, 0.16), (LayUse::Yard, 0.1)];

/// Finds places wide enough to stop at along the roads through the hills.
fn lay_bys(data: &RoadData, number: usize, bend: &[f32], fall_left: &[f32], fall_right: &[f32]) -> Vec<LayBy> {
    let mut out = Vec::new();
    let n = data.x.len();
    for slot in 0..n.div_ceil(LAY_SLOT) {
        let seed = (number * 4096 + slot) as i32;
        if hash2(seed, 0, 801) > 0.86 {
            continue;
        }
        let mut best = None;
        let mut least = 6.5;
        // The straightest and most level of a few places.
        for k in 0..9 {
            let mid = slot * LAY_SLOT + 24 + (hash2(seed, k, 802) * (LAY_SLOT - 48) as f64).floor() as usize;
            if mid < 45 || mid + 46 > n {
                continue;
            }
            let kind = data.kind[mid];
            if !(RoadKind::Highway..=RoadKind::Rough).contains(&kind) {
                continue;
            }
            let uses: &[(LayUse, f64)] = if dryness_at(data.x[mid], data.z[mid]) > 0.35 { &DRY_USES } else { &GREEN_USES };
            let mut use_ = LayUse::View;
            let mut r = hash2(seed, 1, 803);
            for &(name, share) in uses {
                use_ = name;
                r -= share;
                if r < 0.0 {
                    break;
                }
            }
            if use_ == LayUse::Dhaba && data.y[mid] * REAL_HEIGHT > 3000.0 {
                use_ = LayUse::Stall;
            }
            for side in [1, -1] {
                let falls = if side == 1 { fall_left } else { fall_right };
                let half = if use_ == LayUse::Dhaba { 9 } else { 7 };
                let mut cost = 0.0_f64;
                for i in mid - half - 4..=mid + half + 4 {
                    if data.built[i] != Built::Open || data.kind[i] != kind {
                        cost = 99.0;
                    }
                    let fall = f64::from(falls[i]);
                    cost = cost.max(if fall > 0.0 { fall * 1.5 } else { -fall }).max(f64::from(bend[i]).abs() * 260.0);
                }
                // Big ones need the most level ground.
                let wanted = if matches!(use_, LayUse::Dhaba | LayUse::Shrine) { cost * 1.5 } else { cost };
                if wanted < least {
                    least = wanted;
                    best = Some(LayBy { from: mid - half, mid, to: mid + half, side, wide: use_.width(), use_, seed });
                }
            }
        }
        out.extend(best);
    }
    out
}

fn narrow(values: &[f64]) -> Vec<f32> {
    values.iter().map(|&v| v as f32).collect()
}

/// Works out everything that follows from the line of a road. `height_at` is the natural ground.
pub fn ready_road(data: Arc<RoadData>, number: usize, height_at: impl Fn(f64, f64) -> f64) -> RoadLine {
    let n = data.x.len();
    let (mut hx, mut hz) = (vec![0.0_f32; n], vec![0.0_f32; n]);
    for i in 0..n {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
        let (dx, dz) = (data.x[b] - data.x[a], data.z[b] - data.z[a]);
        let l = or_one((dx * dx + dz * dz).sqrt());
        hx[i] = (dx / l) as f32;
        hz[i] = (dz / l) as f32;
    }
    let mut turn = vec![0.0_f64; n];
    for (i, turn) in turn.iter_mut().enumerate().take(n - 1).skip(1) {
        let (ax, az) = (data.x[i] - data.x[i - 1], data.z[i] - data.z[i - 1]);
        let (bx, bz) = (data.x[i + 1] - data.x[i], data.z[i + 1] - data.z[i]);
        // Close to the angle for the small turns between samples.
        *turn = (az * bx - ax * bz) / (ROAD_STEP * ROAD_STEP * ROAD_STEP);
    }
    let wide = |key: fn(&RoadShape) -> f64, bends: bool| {
        // Long vehicles need more room in hairpins, so hill roads are built wider there.
        let mut out: Vec<f64> = data
            .kind
            .iter()
            .zip(&turn)
            .map(|(&k, t)| key(k.shape()) + if !bends || k < RoadKind::Highway { 0.0 } else { ((t.abs() - 0.018).max(0.0) * 27.0).min(1.5) })
            .collect();
        // Widths change over about 60 m where one kind of road becomes another.
        smooth(&mut out, 7, 2);
        narrow(&out)
    };
    let bend = narrow(&turn);
    let (median, paved, level) = (wide(|s| s.median, false), wide(|s| s.paved, true), wide(|s| s.level, true));
    smooth(&mut turn, 3, 2);
    let mut lean = vec![0.0_f64; n];
    let mut steep = vec![0.0_f64; n];
    let (mut fall_left, mut fall_right) = (vec![0.0_f32; n], vec![0.0_f32; n]);
    for i in 0..n {
        let most = match data.kind[i] {
            RoadKind::Rough | RoadKind::Track => 0.03,
            RoadKind::Expressway => 0.035,
            _ => 0.07,
        };
        // A left bend sinks on its left.
        let bank = if data.built[i] == Built::Open { -(turn[i] * 1.6).max(-most).min(most) } else { 0.0 };
        lean[i] = f64::from(bank as f32);
        let out = f64::from(level[i]) + 7.0;
        let (sx, sz) = (f64::from(hz[i]) * out, f64::from(hx[i]) * out);
        let left = height_at(data.x[i] + sx, data.z[i] - sz);
        let right = height_at(data.x[i] - sx, data.z[i] + sz);
        fall_left[i] = (data.y[i] - left) as f32;
        fall_right[i] = (data.y[i] - right) as f32;
        steep[i] = (((left - right).abs() / (2.0 * out) - 0.05) / 0.2).clamp(0.0, 1.0);
    }
    // Decks and tunnels are level, so the lean fades out before them.
    smooth(&mut lean, 2, 2);
    smooth(&mut steep, 5, 2);
    let bank = lean.iter().zip(&data.built).map(|(&l, &b)| if b == Built::Open { l as f32 } else { 0.0 }).collect();
    let lays = lay_bys(&data, number, &bend, &fall_left, &fall_right);
    let mut lay = vec![0.0_f32; n];
    for &LayBy { from, to, side, wide, .. } in &lays {
        for (i, lay) in lay.iter_mut().enumerate().take(to + 5).skip(from - 4) {
            let t = (((i + 5 - from).min(to + 5 - i)) as f64 / 5.0).min(1.0);
            *lay = (f64::from(side) * wide * t * t * (3.0 - 2.0 * t)) as f32;
        }
    }
    let drift = (0..n).map(|i| if data.built[i] == Built::Open { drift_beside(data.x[i], data.z[i], data.y[i], i as f64 * ROAD_STEP) as f32 } else { 0.0 }).collect();
    RoadLine { count: n, median, paved, level, hx, hz, bend, bank, steep: narrow(&steep), fall_left, fall_right, lay, lays, drift, data }
}

/// `v || 1` for lengths.
#[inline(always)]
pub(crate) fn or_one(v: f64) -> f64 {
    if v == 0.0 { 1.0 } else { v }
}

/// How close a place comes to the piece of a line from sample `i` to the next.
#[derive(Clone, Copy)]
pub(crate) struct Beside {
    /// From the line to the place.
    pub ex: f64,
    pub ez: f64,
    /// Along the piece.
    pub dx: f64,
    pub dz: f64,
}

impl Beside {
    #[inline(always)]
    pub fn of(xs: &[f64], zs: &[f64], i: usize, x: f64, z: f64) -> Self {
        let (ax, az) = (xs[i], zs[i]);
        let (dx, dz) = (xs[i + 1] - ax, zs[i + 1] - az);
        let t = (((x - ax) * dx + (z - az) * dz) / or_one(dx * dx + dz * dz)).clamp(0.0, 1.0);
        Self { ex: x - ax - dx * t, ez: z - az - dz * t, dx, dz }
    }

    #[inline(always)]
    pub fn squared(self) -> f64 {
        self.ex * self.ex + self.ez * self.ez
    }
}

/// Anything with a line of samples, for `LineIndex`.
pub trait Line {
    fn points(&self) -> (&[f64], &[f64]);
}

impl Line for RoadLine {
    fn points(&self) -> (&[f64], &[f64]) {
        (&self.data.x, &self.data.z)
    }
}

impl Line for RiverData {
    fn points(&self) -> (&[f64], &[f64]) {
        (&self.x, &self.z)
    }
}

/// Finds the pieces of many lines that are near a place. The cells lie in one flat table, and the pieces of all cells in one
/// list, sorted by cell.
#[derive(Clone, Debug)]
pub struct LineIndex {
    cell: f64,
    /// First cell of the table.
    i0: i64,
    j0: i64,
    across: usize,
    down: usize,
    /// Where the pieces of each cell start, and one more for the end of the last.
    starts: Vec<u32>,
    pieces: Vec<u32>,
}

impl LineIndex {
    /// `lines` are numbered in order. Each piece runs from one sample to the next.
    pub fn new<L: Line>(lines: &[L], cell: f64) -> Self {
        let mut all: Vec<(i64, i64, u32)> = Vec::new();
        for (l, line) in lines.iter().enumerate() {
            let (x, z) = line.points();
            for i in 0..x.len().saturating_sub(1) {
                let at = |v: &[f64]| ((v[i] + v[i + 1]) / 2.0 / cell).floor() as i64;
                // 20 bits are plenty for the samples of one line.
                all.push((at(z), at(x), (l << 20 | i) as u32));
            }
        }
        let Some(&(j, i, _)) = all.first() else {
            return Self { cell, i0: 0, j0: 0, across: 0, down: 0, starts: vec![0], pieces: Vec::new() };
        };
        let (i0, i1, j0, j1) = all.iter().fold((i, i, j, j), |(i0, i1, j0, j1), &(j, i, _)| (i0.min(i), i1.max(i), j0.min(j), j1.max(j)));
        let (across, down) = ((i1 - i0 + 1) as usize, (j1 - j0 + 1) as usize);
        all.sort_unstable();
        let mut starts = vec![0_u32; across * down + 1];
        for &(j, i, _) in &all {
            starts[(j - j0) as usize * across + (i - i0) as usize + 1] += 1;
        }
        for k in 1..starts.len() {
            starts[k] += starts[k - 1];
        }
        Self { cell, i0, j0, across, down, starts, pieces: all.into_iter().map(|(_, _, p)| p).collect() }
    }

    /// Every piece whose middle lies inside a rectangle, or close by, in order. `out` is emptied first.
    pub fn within(&self, x0: f64, z0: f64, x1: f64, z1: f64, out: &mut Vec<u32>) {
        out.clear();
        let range = |from: f64, to: f64, first: i64, count: usize| {
            let a = ((from / self.cell).floor() as i64 - first).max(0);
            let b = ((to / self.cell).floor() as i64 - first).min(count as i64 - 1);
            (a as usize, b)
        };
        let (a, b) = range(x0, x1, self.i0, self.across);
        let (c, d) = range(z0, z1, self.j0, self.down);
        if b < a as i64 || d < c as i64 {
            return;
        }
        for j in c..=d as usize {
            // Neighbouring cells of a row lie side by side in the list.
            let (from, to) = (self.starts[j * self.across + a], self.starts[j * self.across + b as usize + 1]);
            out.extend_from_slice(&self.pieces[from as usize..to as usize]);
        }
        out.sort_unstable();
    }
}

/// The number of the line that a piece from a `LineIndex` belongs to.
#[inline(always)]
pub const fn line_of(piece: u32) -> usize {
    (piece >> 20) as usize
}

/// The sample that a piece starts from.
#[inline(always)]
pub const fn sample_of(piece: u32) -> usize {
    (piece & 0xf_ffff) as usize
}
