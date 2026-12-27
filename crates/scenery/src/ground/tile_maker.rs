//! Makes everything that the graphics card needs to draw four squares of land.
use super::painter::{paint, Brush};
use half::f16;
use rayon::prelude::*;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};
use world::noise::js_round;
use world::{Land, Survey, FAR, ROAD_STEP, TILE};

/// Cells along one side of every square that is drawn, whatever its size.
pub const SQUARE: usize = 64;
/// Squares are made four at a time, because the four that share a coarser one always appear together.
pub const GRID: usize = SQUARE * 2;
/// Corners along one side of the grid.
pub const CORNERS: usize = GRID + 1;
/// Texels along one side: two for each cell, with both edges included.
pub const TEXELS: usize = GRID * 2 + 1;
/// Level 0 squares are 64 m wide, and each level after it is twice as wide.
pub const LEVELS: usize = 8;
/// Levels that carry the lines and wear of roads. Further away a road is only a colour. The original stops at three, which
/// shows as a sudden blur 550 m ahead. A fourth costs 0.5 MB for each sheet that has a road.
pub const ROAD_LEVELS: usize = 4;
/// Sizes that every picture is stored in, each about half as wide as the one before.
pub const MIPS: usize = 4;
pub const FINE_SIDES: [usize; MIPS] = [TEXELS, 128, 64, 32];
pub const COARSE_SIDES: [usize; MIPS] = [CORNERS, 64, 32, 16];

/// Road distances are stored within half of this from zero, so that painted dashes carry on from tile to tile.
pub const ALONG: f64 = 36.0;
/// Gap that stands for "no road near".
pub const NOWHERE: f32 = 80.0;
/// Added to the kind of a road where nothing is painted on it.
pub const NO_LINES: u32 = 8;
/// The number of a road is stored in what remains of its code, from 0 to 126, times this.
pub const ROAD_NUMBER: u32 = 16;

/// Metres along one side of a square.
pub fn size_of(level: usize) -> f64 {
    TILE * f64::from(1u32 << level)
}

/// Finest detail that a level shows, in metres. Half a cell, because colours and slopes are finer than the grid.
pub fn grain_of(level: usize) -> f64 {
    (f64::from(1u32 << level) / 2.0).max(1.0)
}

/// Four squares of land. Pictures are row-major by z then x. Their first and last texels lie exactly on the edges, in every
/// size, so that neighbours agree there.
#[derive(Clone, Debug)]
pub struct TileImage {
    pub level: usize,
    /// Counted in squares of the next level, so that the corner lies at `(tx, tz) * size_of(level + 1)`.
    pub tx: i32,
    pub tz: i32,
    /// `Rg32Float`, `CORNERS` wide: height, and the height that the next coarser tile has there.
    pub heights: Vec<[f32; 2]>,
    /// `Rgba8UnormSrgb` in `FINE_SIDES`, one after the other: colour, and how snowy the place is (1,500 to 5,500 m).
    pub colour: Vec<[u8; 4]>,
    /// `Rgb10a2Unorm` in `FINE_SIDES`: normal toward +X and +Z as 0.5 + 0.5 n, and open sky. Eight bits would show as steps
    /// under a low sun. Flooded tiles store the downhill current in submerged normals.
    pub slope: Vec<u32>,
    /// `R8Unorm` in `FINE_SIDES`: height of water above the ground, 100 + 80 for each metre.
    pub water: Vec<u8>,
    /// `Rgba8Unorm` in `COARSE_SIDES`: shares of rock, loose stones, bare earth and fallen needles. The rest is grass.
    pub ground: Vec<[u8; 4]>,
    /// `Rgba8Unorm` in `COARSE_SIDES`: how much of the loose ground is sand, how rounded its stones are, how much of them fell
    /// from a slope, and how muddy the earth is.
    pub kinds: Vec<[u8; 4]>,
    /// `Rgba16Float`, `TEXELS` wide, not to be filtered by the card: metres left of the middle, metres along within
    /// ±`ALONG` / 2, metres outside the paved edge, and a whole number: kind + `NO_LINES` + `ROAD_NUMBER` × road.
    pub road: Option<Vec<[f16; 4]>>,
    /// Lowest and highest point of each of the four squares, by row and then column.
    pub low: [f32; 4],
    pub high: [f32; 4],
}

impl TileImage {
    pub fn bytes(&self) -> usize {
        self.heights.len() * 8 + (self.colour.len() + self.slope.len() + self.ground.len() + self.kinds.len()) * 4 + self.water.len() + self.road.as_ref().map_or(0, |r| r.len() * 8)
    }
}

thread_local! {
    static SURVEYS: RefCell<(Survey, Survey)> = RefCell::default();
}

/// Makes tiles, from any number of threads at once.
pub struct TileMaker {
    pub land: Arc<Land>,
    /// Lifts the ground to the water that covers it, so that rivers and lakes have a surface of their own.
    pub flooded: bool,
    /// Measures the heights that a tile leans toward as finely as the coarser tile does, so that one turns into the other
    /// without a jump. The original did not, and was up to 7 m off on far mountains.
    pub joined: bool,
    /// How many samples at the start and at the end of each road lie on the road that it joins.
    unpainted: Vec<(usize, usize)>,
}

impl TileMaker {
    pub fn new(land: Arc<Land>) -> Self {
        let unpainted = (0..land.roads.len()).into_par_iter().map(|l| unpainted(&land, l)).collect();
        Self { land, flooded: false, joined: false, unpainted }
    }

    /// Makes the four squares of a level that lie inside square (tx, tz) of the level above it.
    pub fn make(&self, level: usize, tx: i32, tz: i32) -> TileImage {
        SURVEYS.with_borrow_mut(|(fine, coarse)| self.make_with(level, tx, tz, fine, coarse))
    }

    fn make_with(&self, level: usize, tx: i32, tz: i32, s: &mut Survey, coarse: &mut Survey) -> TileImage {
        let land = &*self.land;
        let size = size_of(level + 1);
        let step = size / GRID as f64 / 2.0;
        let (x0, z0) = (f64::from(tx) * size, f64::from(tz) * size);
        // Two more samples on every side: slopes need one, and shares of ground are averaged across the edge.
        const EDGE: usize = 2;
        const SIDE: usize = TEXELS + EDGE * 2;
        land.survey_into(s, x0 - EDGE as f64 * step, z0 - EDGE as f64 * step, step, SIDE, grain_of(level), &[]);
        let painted = paint(land, s, Brush { far: (level as f64 - 2.0).clamp(0.0, 1.0), lines: level < ROAD_LEVELS, growing: false });
        const PAINTED: usize = TEXELS + 2;
        let height = &s.height;

        let mut colour = Vec::with_capacity(total(FINE_SIDES));
        for row in painted.colour.chunks_exact(PAINTED).skip(1).take(TEXELS) {
            colour.extend_from_slice(&row[1..=TEXELS]);
        }
        let (mut slope, mut water) = (Vec::with_capacity(TEXELS * TEXELS), Vec::with_capacity(total(FINE_SIDES)));
        let across = 1.0 / (2.0 * step);
        for j in 0..TEXELS {
            let at = (j + EDGE) * SIDE + EDGE;
            let row = |k: usize| &height[k..k + TEXELS];
            let (here, left, right, up, down) = (row(at), row(at - 1), row(at + 1), row(at - SIDE), row(at + SIDE));
            let wet = &s.water[at..at + TEXELS];
            for i in 0..TEXELS {
                let [h, l, r, u, d] = [here[i], left[i], right[i], up[i], down[i]].map(f64::from);
                let (nx, nz) = ((l - r) * across, (u - d) * across);
                let n = (1.0 + nx * nx + nz * nz).sqrt();
                // Ground that curves upward around a place hides part of the sky.
                let curve = (l + r + u + d - 4.0 * h) / step;
                let open = 158.0 + 77.0 / (1.0 + curve.max(0.0) * 1.6) - curve.min(0.0) * 60.0;
                // Use the fall of the *water surface*, not the sides of its bed. A
                // two-sample halo keeps this identical across neighbouring sheets.
                let (nx, nz) = if self.flooded && f64::from(wet[i]) > h {
                    current(&s.water, at + i, SIDE, step)
                } else {
                    (nx / n, nz / n)
                };
                slope.push([(nx * 0.5 + 0.5) as f32, (nz * 0.5 + 0.5) as f32, (open / 255.0).min(1.0) as f32]);
                water.push(((f64::from(wet[i]) - h) * 80.0 + 100.0).clamp(0.0, 255.0) as u8);
            }
        }

        let (heights, low, high) = {
            // How far apart samples lie changes the ground only where they are coarse.
            let fold = if self.joined && level >= 2 { 2 } else { 1 };
            let across = SQUARE * fold + 1;
            land.survey_into(coarse, x0, z0, step * 4.0 / fold as f64, across, grain_of(level + 1), &[]);
            if self.flooded {
                coarse.height.iter_mut().zip(&coarse.water).for_each(|(h, w)| *h = h.max(*w));
            }
            let above = &coarse.height;
            let mut out = Vec::with_capacity(CORNERS * CORNERS);
            let (mut low, mut high) = ([f32::INFINITY; 4], [f32::NEG_INFINITY; 4]);
            for j in 0..CORNERS {
                for i in 0..CORNERS {
                    let at = (j * 2 + EDGE) * SIDE + i * 2 + EDGE;
                    let h = if self.flooded { height[at].max(s.water[at]) } else { height[at] };
                    let k = ((j / 2) * across + i / 2) * fold;
                    let half = |a: f32, b: f32| ((f64::from(a) + f64::from(b)) / 2.0) as f32;
                    // Corners in the middle of a coarser edge or diagonal lie on its line.
                    let next = match (i & 1, j & 1) {
                        (0, 0) => above[k],
                        (1, 0) => half(above[k], above[k + fold]),
                        (0, _) => half(above[k], above[k + across * fold]),
                        _ => half(above[k + fold], above[k + across * fold]),
                    };
                    out.push([h, next]);
                    // Corners on the seams belong to more than one square.
                    for q in 0..4 {
                        if (if q & 1 == 1 { i >= SQUARE } else { i <= SQUARE }) && (if q >> 1 == 1 { j >= SQUARE } else { j <= SQUARE }) {
                            low[q] = low[q].min(h).min(next);
                            high[q] = high[q].max(h).max(next);
                        }
                    }
                }
            }
            (out, low, high)
        };

        let road = if level < ROAD_LEVELS { self.road(s, EDGE) } else { None };
        let (mut ground, mut kinds) = (halved(&painted.ground), halved(&painted.kinds));
        shrink(&mut colour, FINE_SIDES);
        shrink(&mut slope, FINE_SIDES);
        shrink(&mut water, FINE_SIDES);
        shrink(&mut ground, COARSE_SIDES);
        shrink(&mut kinds, COARSE_SIDES);
        let slope = slope.iter().map(|[x, z, open]| ten(*x) | ten(*z) << 10 | ten(*open) << 20 | 3 << 30).collect();
        TileImage { level, tx, tz, heights, colour, slope, water, ground, kinds, road, low, high }
    }

    fn road(&self, s: &Survey, edge: usize) -> Option<Vec<[f16; 4]>> {
        let rows = || (0..TEXELS).map(|j| (j + edge) * s.side + edge);
        if rows().all(|at| s.gap[at..at + TEXELS].iter().all(|g| f64::from(*g) >= FAR)) {
            return None;
        }
        let mut out = Vec::with_capacity(TEXELS * TEXELS);
        for k in rows().flat_map(|at| at..at + TEXELS) {
            let gap = s.gap[k];
            if f64::from(gap) >= FAR || s.under_bridge(&self.land, k) {
                out.push([f16::ZERO, f16::ZERO, f16::from_f32(NOWHERE), f16::ZERO]);
                continue;
            }
            let l = s.road[k] as usize;
            let line = &self.land.roads[l];
            let along = f64::from(s.along[k]);
            let a = (js_round(along / ROAD_STEP) as usize).min(line.count - 1);
            let (first, last) = self.unpainted[l];
            let bare = a < first || a + last >= line.count;
            let code = line.data.kind[a] as u32 + if bare { NO_LINES } else { 0 } + (l as u32 % 127) * ROAD_NUMBER;
            let along = along - js_round(along / ALONG) * ALONG;
            out.push([s.aside[k], along as f32, gap, code as f32].map(f16::from_f32));
        }
        Some(out)
    }
}

/// How many samples at the start and at the end of a road lie on the road that it joins. Only the larger road has lines there.
fn unpainted(land: &Land, l: usize) -> (usize, usize) {
    let line = &land.roads[l];
    let reach = |join: Option<world::RoadSample>, from: usize, back: bool| -> usize {
        let Some(join) = join.filter(|j| j.road != l) else { return 0 };
        let (Some(other), at) = (land.roads.get(join.road), join.sample) else { return 0 };
        // Where one road simply carries on as another, the lines carry on too.
        if at < 12 || at + 13 > other.count {
            return 0;
        }
        (0..60.min(line.count))
            .find(|n| {
                let i = if back { from - n } else { from + n };
                let least = (at.saturating_sub(90)..other.count.min(at + 90))
                    .map(|k| (other.data.x[k] - line.data.x[i]).hypot(other.data.z[k] - line.data.z[i]) - f64::from(other.paved[k]))
                    .fold(f64::INFINITY, f64::min);
                least > f64::from(line.paved[i]) * 0.5 + 0.8
            })
            .unwrap_or(60.min(line.count))
    };
    (reach(line.data.start, 0, false), reach(line.data.end, line.count - 1, true))
}

#[inline(always)]
fn ten(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 1023.0 + 0.5) as u32
}

/// Averages shares of ground down to one texel for each corner of the grid. `fine` has one more texel on every side.
fn halved(fine: &[[u8; 4]]) -> Vec<[u8; 4]> {
    const SIDE: usize = TEXELS + 2;
    let mut out = Vec::with_capacity(total(COARSE_SIDES));
    for j in 0..CORNERS {
        for i in 0..CORNERS {
            let k = (j * 2 + 1) * SIDE + i * 2 + 1;
            out.push(std::array::from_fn(|c| {
                let at = |k: usize| u32::from(fine[k][c]);
                ((at(k) * 2 + at(k - 1) + at(k + 1) + at(k - SIDE) + at(k + SIDE)) / 6) as u8
            }));
        }
    }
    out
}

/// Texels in all sizes of a picture.
pub const fn total(sides: [usize; MIPS]) -> usize {
    sides[0] * sides[0] + sides[1] * sides[1] + sides[2] * sides[2] + sides[3] * sides[3]
}

/// Something that can be averaged.
trait Texel: Copy {
    type Sum: Copy;
    const NONE: Self::Sum;
    fn add(sum: Self::Sum, v: Self, weight: f32) -> Self::Sum;
    fn mix(sum: Self::Sum, v: Self::Sum, weight: f32) -> Self::Sum;
    fn end(sum: Self::Sum) -> Self;
}

impl Texel for [u8; 4] {
    type Sum = [f32; 4];
    const NONE: [f32; 4] = [0.0; 4];
    #[inline(always)]
    fn add(s: [f32; 4], v: Self, w: f32) -> [f32; 4] {
        std::array::from_fn(|c| s[c] + f32::from(v[c]) * w)
    }
    #[inline(always)]
    fn mix(s: [f32; 4], v: [f32; 4], w: f32) -> [f32; 4] {
        std::array::from_fn(|c| s[c] + v[c] * w)
    }
    #[inline(always)]
    fn end(s: [f32; 4]) -> Self {
        s.map(|v| (v + 0.5) as u8)
    }
}

impl Texel for [f32; 3] {
    type Sum = [f32; 3];
    const NONE: [f32; 3] = [0.0; 3];
    #[inline(always)]
    fn add(s: [f32; 3], v: Self, w: f32) -> [f32; 3] {
        std::array::from_fn(|c| s[c] + v[c] * w)
    }
    #[inline(always)]
    fn mix(s: [f32; 3], v: [f32; 3], w: f32) -> [f32; 3] {
        Self::add(s, v, w)
    }
    #[inline(always)]
    fn end(s: [f32; 3]) -> Self {
        s
    }
}

impl Texel for u8 {
    type Sum = f32;
    const NONE: f32 = 0.0;
    #[inline(always)]
    fn add(s: f32, v: u8, w: f32) -> f32 {
        s + f32::from(v) * w
    }
    #[inline(always)]
    fn mix(s: f32, v: f32, w: f32) -> f32 {
        s + v * w
    }
    #[inline(always)]
    fn end(s: f32) -> u8 {
        (s + 0.5) as u8
    }
}

/// Which texels of the larger picture make up one of the smaller, and how much each counts.
type Share = (usize, Vec<f32>);

fn shares(from: usize, to: usize) -> Vec<Share> {
    let wide = (from - 1) as f32 / (to - 1) as f32;
    (0..to)
        .map(|i| {
            // The edges are averaged only along themselves, so that both sheets that share one get the same.
            if i == 0 || i == to - 1 {
                return (if i == 0 { 0 } else { from - 1 }, vec![1.0]);
            }
            let middle = i as f32 * wide;
            let first = (middle - wide).ceil().max(0.0) as usize;
            let last = ((middle + wide).floor() as usize).min(from - 1);
            let mut w: Vec<f32> = (first..=last).map(|k| (1.0 - (k as f32 - middle).abs() / wide).max(0.0)).collect();
            let sum: f32 = w.iter().sum();
            w.iter_mut().for_each(|w| *w /= sum);
            (first, w)
        })
        .collect()
}

/// Adds the smaller sizes of a picture behind it.
fn shrink<T: Texel>(texels: &mut Vec<T>, sides: [usize; MIPS]) {
    static SHARES: OnceLock<[[Vec<Share>; MIPS - 1]; 2]> = OnceLock::new();
    let all = SHARES.get_or_init(|| [FINE_SIDES, COARSE_SIDES].map(|s| std::array::from_fn(|k| shares(s[k], s[k + 1]))));
    texels.reserve_exact(total(sides) - texels.len());
    let mut start = 0;
    for (k, shares) in all[usize::from(sides[0] == CORNERS)].iter().enumerate() {
        let (from, to) = (sides[k], sides[k + 1]);
        let end = start + from * from;
        // First along the rows, then down the columns.
        let mut narrow = Vec::with_capacity(from * to);
        for row in texels[start..end].chunks_exact(from) {
            narrow.extend(shares.iter().map(|(first, w)| row[*first..].iter().zip(w).fold(T::NONE, |s, (v, w)| T::add(s, *v, *w))));
        }
        let mut row = vec![T::NONE; to];
        for (first, w) in shares {
            row.fill(T::NONE);
            for (r, w) in narrow[first * to..].chunks_exact(to).zip(w) {
                row.iter_mut().zip(r).for_each(|(s, v)| *s = T::mix(*s, *v, *w));
            }
            texels.extend(row.iter().map(|s| T::end(*s)));
        }
        start = end;
    }
}

/// The packed current has length at most 0.25. Half-speed rapids start
/// around a 0.7% grade. Missing samples beyond a bank imply no fall.
fn current(water: &[f32], k: usize, side: usize, step: f64) -> (f64, f64) {
    let fall = |stride: usize| {
        let (a, b) = (water[k - stride], water[k + stride]);
        if a.is_finite() && b.is_finite() { f64::from(a - b) / (4. * step) } else { 0. }
    };
    let (x, z) = (fall(2), fall(2 * side));
    let scale = 0.25 / (0.012_f64.powi(2) + x * x + z * z).sqrt();
    (x * scale, z * scale)
}

#[test]
fn current_follows_the_water_level_and_ignores_missing_banks() {
    let mut water = [10.; 25];
    assert_eq!(current(&water, 12, 5, 1.), (0., 0.));
    water[10] = 10.15;
    water[22] = 10.1;
    let (x, z) = current(&water, 12, 5, 1.);
    assert!(x > 0. && z < 0. && x.hypot(z) <= 0.25);
    water[14] = f32::NEG_INFINITY;
    let (x, z) = current(&water, 12, 5, 1.);
    assert!(x == 0. && z < 0.);
}
