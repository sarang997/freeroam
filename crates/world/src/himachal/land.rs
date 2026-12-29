//! The ground itself: real heights and land cover, with roads and rivers cut into them.
use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};

use super::cubic::{cubic, weights};
use super::lattice::{Frame, Gully, Noise};
use super::pack::{Built, PlaceKind, RiverData, RoadKind, WorldData, BLOCK, BLOCK_SIZE, COARSE, FINE, ROAD_STEP};
use super::roads::{line_of, or_one, ready_road, sample_of, Beside, LineIndex, RoadLine, EARTHWORKS};
use crate::noise::{js_round, js_sign, smoothstep, value_noise};
use crate::types::Xz;

/// Kinds of land cover, as the European Space Agency's WorldCover map numbers them. Orchards count as trees there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Cover {
    #[default]
    None = 0,
    Trees = 10,
    Shrub = 20,
    Grass = 30,
    Crops = 40,
    Orchard = 45,
    Built = 50,
    Bare = 60,
    Snow = 70,
    Water = 80,
    Wetland = 90,
    Moss = 100,
}

impl Cover {
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            10 => Self::Trees,
            20 => Self::Shrub,
            30 => Self::Grass,
            40 => Self::Crops,
            45 => Self::Orchard,
            50 => Self::Built,
            60 => Self::Bare,
            70 => Self::Snow,
            80 => Self::Water,
            90 => Self::Wetland,
            100 => Self::Moss,
            _ => Self::None,
        }
    }
}

/// Stands for "nowhere near one".
pub const FAR: f64 = 1000.0;
/// Metres beyond the end of a bridge that are laid as road where neighbouring pieces leave a wedge.
const WEDGE: f64 = 1.6;
/// Metres from the edge of the tarmac within which meeting roads share their height.
const BLEND: f64 = 1.5;
/// Metres beyond a river's bed that its banks are shaped.
const BANKS: f64 = 26.0;
/// Farmland reaches this many times as far as the houses.
const FARMS: f64 = 3.1;
const NEIGHBOURHOOD: f64 = 512.0;
const ACROSS: i64 = BLOCK as i64;

/// Everything about a square of ground, on an even grid. Row-major by z then x.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    pub x0: f64,
    pub z0: f64,
    pub step: f64,
    /// Samples a side.
    pub side: usize,
    pub height: Vec<f32>,
    /// Steepness of the natural ground, as rise over run.
    pub slope: Vec<f32>,
    /// Metres outside the edge of the nearest road's tarmac. Negative on it, and `FAR` where there is none.
    pub gap: Vec<f32>,
    /// Metres left of the middle of that road, and metres along it.
    pub aside: Vec<f32>,
    pub along: Vec<f32>,
    /// Number of that road, or -1.
    pub road: Vec<i16>,
    /// Metres outside the edge of the nearest river's water, and outside its stony bed.
    pub shore: Vec<f32>,
    pub bank: Vec<f32>,
    /// Share of terraced fields.
    pub terraced: Vec<f32>,
    /// Height of the water at or beside this sample, or -Infinity where there is none.
    pub water: Vec<f32>,
}

impl Survey {
    /// Where a sample lies in the world.
    #[inline]
    pub fn place(&self, k: usize) -> Xz {
        Xz::new(self.x0 + (k % self.side) as f64 * self.step, self.z0 + (k / self.side) as f64 * self.step)
    }

    /// Whether the road nearest to a sample crosses over it on a bridge. The deck carries that road, so the ground does not
    /// show it. At the ends of a bridge the ground comes up to just under the deck, and is still road.
    pub fn under_bridge(&self, land: &Land, k: usize) -> bool {
        let Some(road) = usize::try_from(self.road[k]).ok().and_then(|l| land.roads.get(l)) else { return false };
        let a = (js_round(f64::from(self.along[k]) / ROAD_STEP) as usize).min(road.count - 1);
        road.built[a] == Built::Bridge && f64::from(self.height[k]) < road.y[a] - 0.9
    }
}

/// A tunnel whose inside is open instead of the hill above it. Lists of them are what the original calls `OpenTunnels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpenTunnel {
    pub road: usize,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub z0: f64,
    pub x1: f64,
    pub z1: f64,
}

/// Metres from its middle that each kind of place is built up. Cities on the plains are on the satellite map already.
const fn town_reach(kind: PlaceKind) -> f64 {
    match kind {
        PlaceKind::City => 560.0,
        PlaceKind::Town => 300.0,
        PlaceKind::Village => 125.0,
        PlaceKind::Sight | PlaceKind::Pass => 0.0,
    }
}

/// Old villages without a town around them: Malana, and those above Manali, Naggar and Jagatsukh. x, z and metres to the edge.
const HAMLETS: [(f64, f64, f64); 5] = [(961.0, -15919.0, 105.0), (-420.0, -19560.0, 90.0), (-420.0, -17010.0, 85.0), (190.0, -18590.0, 80.0), (-1640.0, -14230.0, 80.0)];

#[derive(Clone, Copy, Debug)]
struct Town {
    x: f64,
    z: f64,
    reach: f64,
}

/// Places whose houses or farms may reach into each square of the map, in one list sorted by square.
#[derive(Debug, Default)]
struct Towns {
    i0: i64,
    j0: i64,
    across: i64,
    starts: Vec<u32>,
    towns: Vec<Town>,
}

impl Towns {
    fn new(data: &WorldData, hamlets: &[Town]) -> Self {
        let mut all: Vec<(i64, i64, usize, Town)> = Vec::new();
        let places = data.places.iter().map(|p| Town { x: p.x, z: p.z, reach: town_reach(p.kind) }).chain(hamlets.iter().copied());
        for (n, p) in places.enumerate() {
            let reach = p.reach;
            if reach == 0.0 {
                continue;
            }
            let most = reach * FARMS * 1.3;
            let square = |v: f64| (v / NEIGHBOURHOOD).floor() as i64;
            for j in square(p.z - most)..=square(p.z + most) {
                for i in square(p.x - most)..=square(p.x + most) {
                    all.push((j, i, n, Town { x: p.x, z: p.z, reach }));
                }
            }
        }
        let Some(&(j, i, ..)) = all.first() else { return Self::default() };
        let (i0, i1, j0, j1) = all.iter().fold((i, i, j, j), |(a, b, c, d), &(j, i, ..)| (a.min(i), b.max(i), c.min(j), d.max(j)));
        let across = i1 - i0 + 1;
        all.sort_unstable_by_key(|&(j, i, n, _)| (j, i, n));
        let mut starts = vec![0; (across * (j1 - j0 + 1)) as usize + 1];
        for &(j, i, ..) in &all {
            starts[((j - j0) * across + i - i0) as usize + 1] += 1;
        }
        for k in 1..starts.len() {
            starts[k] += starts[k - 1];
        }
        Self { i0, j0, across, starts, towns: all.into_iter().map(|t| t.3).collect() }
    }

    fn near(&self, x: f64, z: f64) -> &[Town] {
        let (i, j) = ((x / NEIGHBOURHOOD).floor() as i64 - self.i0, (z / NEIGHBOURHOOD).floor() as i64 - self.j0);
        if i < 0 || i >= self.across || j < 0 {
            return &[];
        }
        match self.starts.get((j * self.across + i) as usize..=(j * self.across + i) as usize + 1) {
            Some(&[from, to]) => &self.towns[from as usize..to as usize],
            _ => &[],
        }
    }
}

/// Height of still water at each fine cell that has some, block by block as the fine grid.
#[derive(Debug, Default)]
struct Lakes {
    slots: Vec<i32>,
    level: Vec<f32>,
}

impl Lakes {
    fn new(data: &WorldData) -> Self {
        let mut out = Self::default();
        for lake in &data.lakes {
            for run in lake.rows.chunks_exact(3) {
                let j = i64::from(run[0]);
                for i in i64::from(run[1])..=i64::from(run[2]) {
                    let block = block_of(i, j, data.blocks_across) as usize;
                    if block >= out.slots.len() {
                        out.slots.resize(block + 1, -1);
                    }
                    if out.slots[block] < 0 {
                        out.slots[block] = (out.level.len() / (BLOCK * BLOCK)) as i32;
                        out.level.resize(out.level.len() + BLOCK * BLOCK, f32::NEG_INFINITY);
                    }
                    out.level[out.slots[block] as usize * BLOCK * BLOCK + cell_of(i, j)] = lake.level as f32;
                }
            }
        }
        out
    }

    #[inline]
    fn at(&self, i: i64, j: i64, across: usize) -> f32 {
        if i < 0 || j < 0 {
            return f32::NEG_INFINITY;
        }
        match self.slots.get(block_of(i, j, across) as usize) {
            Some(&slot) if slot >= 0 => self.level[slot as usize * BLOCK * BLOCK + cell_of(i, j)],
            _ => f32::NEG_INFINITY,
        }
    }
}

/// The block that holds a fine sample. Numbers run on from one row of blocks to the next, as in the original, so a place
/// beyond the eastern edge reads what lies at the western one.
#[inline(always)]
fn block_of(i: i64, j: i64, across: usize) -> i64 {
    j.div_euclid(ACROSS) * across as i64 + i.div_euclid(ACROSS)
}

/// Where in its block a fine sample lies.
#[inline(always)]
fn cell_of(i: i64, j: i64) -> usize {
    (j.rem_euclid(ACROSS) * ACROSS + i.rem_euclid(ACROSS)) as usize
}

/// Bounds of the ground that a road allows at a sample: from the road that asks most of it, and from the nearest road.
#[derive(Clone, Copy)]
struct Cut {
    low: f32,
    high: f32,
    near_low: f32,
    near_high: f32,
}

const UNCUT: Cut = Cut { low: -1e9, high: 1e9, near_low: 0.0, near_high: 0.0 };

/// Shares of the roads that meet at a sample. `edge` and `top` belong to the road that is being laid.
#[derive(Clone, Copy)]
struct Meeting {
    edge: f32,
    top: f32,
    share: f32,
    mean: f32,
    least: f32,
    utmost: f32,
}

const UNMET: Meeting = Meeting { edge: FAR as f32, top: 0.0, share: 0.0, mean: 0.0, least: 1e9, utmost: -1e9 };

/// The nearest river at a sample.
#[derive(Clone, Copy, Default)]
struct Stream {
    level: f32,
    half: f32,
    bed: f32,
}

/// Memory that surveys on one thread share.
#[derive(Default)]
struct Scratch {
    gx: Vec<f32>,
    gz: Vec<f32>,
    around: Vec<f32>,
    columns: Vec<Weights>,
    rows: Vec<Weights>,
    lines: Vec<[f64; 2]>,
    crops: Vec<f32>,
    wet: Vec<f32>,
    fine: Vec<f32>,
    across: Vec<(usize, f64)>,
    gullies: [Gully; 4],
    noises: [Noise; 7],
    streams: Vec<Stream>,
    cuts: Vec<Cut>,
    meetings: Vec<Meeting>,
    pieces: Vec<u32>,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = RefCell::default();
    static PIECES: Cell<Vec<u32>> = const { Cell::new(Vec::new()) };
    static POINT: Cell<Survey> = Cell::default();
}

/// Lends out a list for `LineIndex::within`. A call inside another simply gets a new one.
pub(super) fn with_pieces<T>(f: impl FnOnce(&mut Vec<u32>) -> T) -> T {
    let mut pieces = PIECES.take();
    let out = f(&mut pieces);
    PIECES.set(pieces);
    out
}

/// How much the four samples around a place count for its height and for its steepness.
#[derive(Clone, Copy, Default)]
struct Weights {
    at: usize,
    height: [f64; 4],
    slope: [f64; 4],
}

/// Weights for `side` places that start at `from` and are `by` apart, on a line of `count` samples.
fn weigh(out: &mut Vec<Weights>, side: usize, from: f64, by: f64, count: usize) {
    out.clear();
    let last = count as f64 - 1.0;
    out.extend((0..side).map(|k| {
        // Past its edges the world carries on as its own mirror image.
        let mut p = from + k as f64 * by;
        let mut way = 1.0;
        if p < 0.0 {
            (p, way) = (-p, -1.0);
        }
        if p > last {
            (p, way) = (2.0 * last - p, -way);
        }
        p = p.max(0.0).min(count as f64 - 1.000001);
        let i = p.floor();
        let f = p - i;
        let f2 = f * f;
        Weights {
            at: i as usize,
            height: weights(f),
            slope: [(-0.5 + 2.0 * f - 1.5 * f2) * way, (-5.0 * f + 4.5 * f2) * way, (0.5 + 4.0 * f - 4.5 * f2) * way, (-f + 1.5 * f2) * way],
        }
    }));
}

/// The Himachal world: real heights and land cover, with roads and rivers cut into them. It never changes once it is made,
/// so share it between threads as an `Arc<Land>`.
pub struct Land {
    pub data: WorldData,
    pub roads: Vec<RoadLine>,
    pub road_index: LineIndex,
    pub river_index: LineIndex,
    pub bounds: Bounds,
    lakes: Lakes,
    towns: Towns,
    /// Whether houses gather in clusters with irregular plans. See `enliven`.
    pub organic: bool,
    pub stations: Vec<super::Station>,
    /// Made when somebody first asks: see `sites_of`, `sign_book` and `RoadNet`.
    pub(super) parked: OnceLock<super::parked::ParkedTiles>,
    pub(super) sites: OnceLock<super::sites::SiteBook>,
    pub(super) signs: OnceLock<super::signs::SignStore>,
    pub(super) graph: OnceLock<super::net::RoadGraph>,
    pub(super) establishments: OnceLock<Vec<super::establishments::Establishment>>,
}

/// `v` held between the first and last sample of a survey, as whole numbers. The range is empty when it lies outside.
#[inline(always)]
fn span(low: f64, high: f64, from: f64, step: f64, side: usize) -> std::ops::Range<usize> {
    let a = ((low - from) / step).ceil().max(0.0);
    let b = ((high - from) / step).floor().min(side as f64 - 1.0);
    if b < a { 0..0 } else { a as usize..b as usize + 1 }
}

impl Land {
    /// Reads the world file as it is on disk and makes the land from it.
    pub fn load(file: &[u8]) -> anyhow::Result<Self> {
        Ok(Self::new(super::pack::unpack_world(file)?))
    }

    pub fn new(data: WorldData) -> Self {
        let bounds = Bounds { x0: data.x0, z0: data.z0, x1: data.x0 + (data.width - 1) as f64 * COARSE, z1: data.z0 + (data.height - 1) as f64 * COARSE };
        let mut land = Self {
            bounds,
            lakes: Lakes::new(&data),
            towns: Towns::new(&data, &[]),
            organic: false,
            roads: Vec::new(),
            road_index: LineIndex::new::<RoadLine>(&[], 64.0),
            river_index: LineIndex::new(&data.rivers, 128.0),
            data,
            stations: Vec::new(),
            parked: OnceLock::new(),
            sites: OnceLock::new(),
            signs: OnceLock::new(),
            graph: OnceLock::new(),
            establishments: OnceLock::new(),
        };
        land.roads = land.data.roads.iter().enumerate().map(|(number, r)| ready_road(Arc::clone(r), number, |x, z| land.smooth_at(x, z))).collect();
        land.road_index = LineIndex::new(&land.roads, 64.0);
        land
    }

    /// Lets villages grow as they do in the hills: houses crowd around yards and lanes, their plans are irregular, and old
    /// hamlets that the map only has names for are built. Roads and ground stay as they are. Without it every building stands
    /// where the original game has it.
    pub fn enliven(mut self) -> Self {
        self.organic = true;
        self.towns = Towns::new(&self.data, &HAMLETS.map(|(x, z, reach)| Town { x, z, reach }));
        self
    }

    /// How deep a place lies inside an old hamlet: 1 in its middle, 0 outside.
    pub fn hamlet(&self, x: f64, z: f64) -> f64 {
        if !self.organic {
            return 0.0;
        }
        HAMLETS.iter().map(|&(hx, hz, reach)| 1.0 - (x - hx).hypot(z - hz) / reach).fold(0.0, f64::max)
    }

    #[inline]
    pub fn rivers(&self) -> &[RiverData] {
        &self.data.rivers
    }

    /// Real ground without detail, roads or rivers.
    pub fn smooth_at(&self, x: f64, z: f64) -> f64 {
        let WorldData { x0, z0, width, height, heights, .. } = &self.data;
        cubic(heights, *width, *height, (x - x0) / COARSE, (z - z0) / COARSE) + self.residual(x, z)
    }

    /// What the fine grid adds to the coarse one, smoothly between its samples.
    fn residual(&self, x: f64, z: f64) -> f64 {
        let u = (x - self.data.x0) / FINE;
        let v = (z - self.data.z0) / FINE;
        let (i, j) = (u.floor(), v.floor());
        let (a, b) = (i as i64, j as i64);
        let Some(start) = self.data.blocks.start(block_of(a, b, self.data.blocks_across)) else { return 0.0 };
        let (l, t) = (a.rem_euclid(ACROSS), b.rem_euclid(ACROSS));
        let mut patch = [0.0_f32; 16];
        if (1..ACROSS - 2).contains(&l) && (1..ACROSS - 2).contains(&t) && a >= 0 && b >= 0 {
            // All of it lies in one block.
            for (r, row) in patch.chunks_exact_mut(4).enumerate() {
                let at = start + (t as usize + r - 1) * BLOCK + l as usize - 1;
                row.copy_from_slice(&self.data.blocks.heights()[at..at + 4]);
            }
        } else {
            for (k, v) in patch.iter_mut().enumerate() {
                *v = self.fine(a + (k % 4) as i64 - 1, b + (k / 4) as i64 - 1);
            }
        }
        cubic(&patch, 4, 4, u - i + 1.0, v - j + 1.0)
    }

    #[inline]
    fn fine(&self, i: i64, j: i64) -> f32 {
        if i < 0 || j < 0 {
            return 0.0;
        }
        self.data.blocks.start(block_of(i, j, self.data.blocks_across)).map_or(0.0, |at| self.data.blocks.heights()[at + cell_of(i, j)])
    }

    /// How much of the fine grid is present at one of its samples. It fades out beside blocks that were not kept, as the
    /// baker did.
    fn known(&self, i: i64, j: i64) -> f64 {
        let (blocks, across) = (&self.data.blocks, self.data.blocks_across as i64);
        let (a, b) = (i.div_euclid(ACROSS), j.div_euclid(ACROSS));
        let has = |p: i64, q: i64| blocks.has(q * across + p);
        if i < 0 || j < 0 || !has(a, b) {
            return 0.0;
        }
        let (l, t) = (i - a * ACROSS, j - b * ACROSS);
        let (r, d) = (ACROSS - l, ACROSS - t);
        let mut gap = 14;
        for (near, p, q) in [(l, a - 1, b), (r, a + 1, b), (t, a, b - 1), (d, a, b + 1)] {
            if near < gap && !has(p, q) {
                gap = near;
            }
        }
        gap as f64 / 14.0
    }

    /// Land cover at one place, without blending.
    pub fn cover_at(&self, x: f64, z: f64) -> Cover {
        let WorldData { x0, z0, width, height, blocks, blocks_across, land, .. } = &self.data;
        let mirror = |v: f64, most: i64| {
            let v = js_round(v) as i64;
            if v < 0 { -v } else if v > most { 2 * most - v } else { v }
        };
        let (i, j) = (mirror((x - x0) / FINE, (*width as i64 - 1) * 4), mirror((z - z0) / FINE, (*height as i64 - 1) * 4));
        if i < 0 || j < 0 {
            return Cover::Grass;
        }
        Cover::from_u8(match blocks.start(block_of(i, j, *blocks_across)) {
            Some(at) => blocks.land()[at + cell_of(i, j)],
            None => {
                let (a, b) = ((((i + 2) / 4) as usize).min(width - 1), (((j + 2) / 4) as usize).min(height - 1));
                land[b * width + a]
            }
        })
    }

    /// 1 in the middle of a town or village, 0 at the edge of its houses, and below that out to the edge of its farms at -1.
    pub fn settled(&self, x: f64, z: f64) -> f64 {
        let towns = self.towns.near(x, z);
        if towns.is_empty() {
            return -2.0;
        }
        // Lanes run out from the middle, and gullies cut in between them.
        let ragged = 0.72 + value_noise(x * 0.011, z * 0.011, 341) * 0.62;
        let mut most = -2.0_f64;
        for t in towns {
            let (dx, dz) = (x - t.x, z - t.z);
            let d = (dx * dx + dz * dz).sqrt() / (t.reach * ragged);
            most = most.max(if d < 1.0 { 1.0 - d } else { (1.0 - d) / (FARMS - 1.0) });
        }
        most
    }

    /// What the land is used for: its cover, with the towns, fields and orchards that a satellite takes for woods and grass.
    pub fn use_at(&self, x: f64, z: f64, y: f64, slope: f64) -> Cover {
        let cover = self.ragged_cover(x, z);
        let town = self.settled(x, z);
        if town <= -1.0 || matches!(cover, Cover::Water | Cover::Built) {
            return cover;
        }
        if town > 0.0 && slope < 0.85 {
            return Cover::Built;
        }
        let real = y * 5.0;
        if real > 1150.0 && real < 2750.0 && slope < 0.62 && z < 3000.0 && matches!(cover, Cover::Trees | Cover::Grass) && value_noise(x * 0.0085, z * 0.0085, 342) > 0.42 {
            return Cover::Orchard;
        }
        if farmed(x, z, cover, town) { Cover::Crops } else { cover }
    }

    /// Land cover with ragged borders in place of the squares that it is stored in.
    pub fn ragged_cover(&self, x: f64, z: f64) -> Cover {
        let bent = |a: i32, b: i32| value_noise(x * 0.083, z * 0.083, a) - 0.5 + (value_noise(x * 0.31, z * 0.31, b) - 0.5) * 0.45;
        let (a, b) = (bent(331, 332), bent(333, 334));
        let WorldData { x0, z0, blocks, blocks_across, .. } = &self.data;
        let near = blocks.has(((z - z0) / BLOCK_SIZE).floor() as i64 * *blocks_across as i64 + ((x - x0) / BLOCK_SIZE).floor() as i64);
        let wide = if near { FINE * 1.15 } else { COARSE * 1.15 };
        self.cover_at(x + a * wide, z + b * wide)
    }

    /// Metres from a place to the level strip of the nearest road, or `reach` if none is that close. Bridges and tunnels
    /// count too.
    pub fn road_gap(&self, x: f64, z: f64, reach: f64) -> f64 {
        let most = reach + 20.0;
        with_pieces(|pieces| {
            self.road_index.within(x - most, z - most, x + most, z + most, pieces);
            pieces.iter().fold(reach, |least, &piece| {
                let (r, i) = (&self.roads[line_of(piece)], sample_of(piece));
                let b = Beside::of(&r.x, &r.z, i, x, z);
                let lay = f64::from(r.lay[i]) * js_sign(b.ex * b.dz - b.ez * b.dx);
                least.min(b.squared().sqrt() - f64::from(r.level[i]) - lay.max(0.0))
            })
        })
    }

    /// Metres from a place to the stony bed of the nearest river, or `reach` if none is that close.
    pub fn river_gap(&self, x: f64, z: f64, reach: f64) -> f64 {
        let most = reach + 60.0;
        with_pieces(|pieces| {
            self.river_index.within(x - most, z - most, x + most, z + most, pieces);
            pieces.iter().fold(reach, |least, &piece| {
                let (r, i) = (&self.data.rivers[line_of(piece)], sample_of(piece));
                least.min(Beside::of(&r.x, &r.z, i, x, z).squared().sqrt() - f64::from(r.bed[i].max(r.bed[i + 1])))
            })
        })
    }

    /// Height of still water at a place, or -Infinity.
    pub fn lake_at(&self, x: f64, z: f64) -> f64 {
        let (i, j) = (js_round((x - self.data.x0) / FINE), js_round((z - self.data.z0) / FINE));
        f64::from(self.lakes.at(i as i64, j as i64, self.data.blocks_across))
    }

    /// Measures a square of ground. `grain` is the spacing of the mesh that will show it: anything finer is left out, and
    /// the same place always gets the same height for the same grain. Tunnels are left closed unless they are named in `open`.
    pub fn survey(&self, x0: f64, z0: f64, step: f64, side: usize, grain: f64, open: &[OpenTunnel]) -> Survey {
        let mut out = Survey::default();
        self.survey_into(&mut out, x0, z0, step, side, grain, open);
        out
    }

    /// The same as `survey`, in the memory of an earlier one.
    #[allow(clippy::too_many_arguments)]
    pub fn survey_into(&self, out: &mut Survey, x0: f64, z0: f64, step: f64, side: usize, grain: f64, open: &[OpenTunnel]) {
        let n = side * side;
        (out.x0, out.z0, out.step, out.side) = (x0, z0, step, side);
        let far = FAR as f32;
        for (list, v) in [
            (&mut out.height, 0.0),
            (&mut out.slope, 0.0),
            (&mut out.gap, far),
            (&mut out.aside, 0.0),
            (&mut out.along, 0.0),
            (&mut out.shore, far),
            (&mut out.bank, far),
            (&mut out.terraced, 0.0),
            (&mut out.water, f32::NEG_INFINITY),
        ] {
            list.clear();
            list.resize(n, v);
        }
        out.road.clear();
        out.road.resize(n, -1);
        if n == 0 {
            return;
        }
        SCRATCH.with_borrow_mut(|scratch| {
            self.lay_base(out, grain, scratch);
            self.add_detail(out, grain, scratch);
            if grain <= 32.0 {
                self.carve_rivers(out, scratch);
            }
            self.cut_roads(out, grain, open, scratch);
        });
        // Grade the turnout into the same height grid sampled by tyres and ground tiles.
        if grain <= 8. {
            for a in &self.stations {
                let reach = step * side as f64;
                if a.x < x0 - 49. || a.x > x0 + reach + 49. || a.z < z0 - 49. || a.z > z0 + reach + 49. {continue;}
                for j in span(a.z - 49., a.z + 49., z0, step, side) {
                    for i in span(a.x - 49., a.x + 49., x0, step, side) {
                        let (u, d) = a.local(x0 + i as f64 * step, z0 + j as f64 * step);
                        if u.abs() >= 39. || d < -a.paved || d > a.office() + 9. { continue; }
                        let k = j * side + i;
                        let t = (d / 2.3).min((a.office() + 9. - d) / 6.).min((39. - u.abs()) / 8.).clamp(0., 1.);
                        out.height[k] += (a.at(u, d).y as f32 - out.height[k]) * (t * t * (3. - 2. * t)) as f32;
                        // Reuse the road's material, edge line, tyre grip and grit
                        // through each driveway. Never paint over the centre line.
                        let gap = a.pavement(u, d).max(-d - 1.6);
                        if gap < 2.5 && gap < f64::from(out.gap[k]) {
                            if out.road[k] != a.road as i16 {
                                let way = f64::from(a.way);
                                out.road[k] = a.road as i16;
                                out.along[k] = (a.s + u * way) as f32;
                                out.aside[k] = ((a.paved + d) * way) as f32;
                            }
                            out.gap[k] = gap as f32;
                        }
                    }
                }
            }
        }
        if grain <= 16.0 && !self.lakes.slots.is_empty() {
            self.fill_lakes(out);
        }
    }

    /// Height of the drivable ground at one place, exactly as a one-metre survey would have it.
    pub fn height_at(&self, x: f64, z: f64, open: &[OpenTunnel]) -> f64 {
        let mut point = POINT.take();
        self.survey_into(&mut point, x, z, 1.0, 1, 1.0, open);
        let y = f64::from(point.height[0]);
        POINT.set(point);
        y
    }

    fn fill_lakes(&self, s: &mut Survey) {
        let frame = Frame { x0: s.x0, z0: s.z0, step: s.step, side: s.side };
        let columns: Vec<i64> = (0..s.side).map(|i| js_round((frame.x(i) - self.data.x0) / FINE) as i64).collect();
        for (j, row) in s.water.chunks_exact_mut(s.side).enumerate() {
            let j = js_round((frame.z(j) - self.data.z0) / FINE) as i64;
            for (water, &i) in row.iter_mut().zip(&columns) {
                *water = water.max(self.lakes.at(i, j, self.data.blocks_across));
            }
        }
    }

    /// Real heights, blended smoothly. Weights are shared along rows and columns, which makes this quick.
    fn lay_base(&self, s: &mut Survey, grain: f64, scratch: &mut Scratch) {
        let Survey { x0, z0, step, side, .. } = *s;
        let data = &self.data;
        let Scratch { gx, gz, around, columns, rows, lines, .. } = scratch;
        for list in [&mut *gx, &mut *gz] {
            list.clear();
            list.resize(side * side, 0.0);
        }
        let mut spread = |values: &[f32], across: usize, down: usize, u0: f64, v0: f64, by: f64| {
            weigh(columns, side, u0, by, across);
            weigh(rows, side, v0, by, down);
            let scale = by / step;
            let first = columns.iter().map(|w| w.at).min().unwrap_or(0).saturating_sub(1);
            let last = (columns.iter().map(|w| w.at).max().unwrap_or(0) + 2).min(across - 1);
            for (j, w) in rows.iter().enumerate() {
                let row = |r: usize| &values[r * across + first..=r * across + last];
                let four = [row(w.at.saturating_sub(1)), row(w.at), row((w.at + 1).min(down - 1)), row((w.at + 2).min(down - 1))];
                // Every column is blended along z once, however many samples share it.
                lines.clear();
                lines.extend((0..=last - first).map(|c| {
                    let v = four.map(|r| f64::from(r[c]));
                    let blend = |by: &[f64; 4]| v[0] * by[0] + v[1] * by[1] + v[2] * by[2] + v[3] * by[3];
                    [blend(&w.height), blend(&w.slope)]
                }));
                let at = j * side..(j + 1) * side;
                let out = s.height[at.clone()].iter_mut().zip(&mut gx[at.clone()]).zip(&mut gz[at]);
                for (c, ((height, gx), gz)) in columns.iter().zip(out) {
                    let (mut h, mut x, mut z) = (0.0, 0.0, 0.0);
                    for q in 0..4 {
                        let [line, steep] = lines[(c.at + q).saturating_sub(1).min(across - 1) - first];
                        h += line * c.height[q];
                        x += line * c.slope[q];
                        z += steep * c.height[q];
                    }
                    *height = (f64::from(*height) + h) as f32;
                    *gx = (f64::from(*gx) + x * scale) as f32;
                    *gz = (f64::from(*gz) + z * scale) as f32;
                }
            }
        };
        spread(&data.heights, data.width, data.height, (x0 - data.x0) / COARSE, (z0 - data.z0) / COARSE, step / COARSE);
        if grain <= 16.0 {
            // Copy the fine samples around the square into one grid. Most of the world has none.
            let i0 = ((x0 - data.x0) / FINE).floor() - 1.0;
            let j0 = ((z0 - data.z0) / FINE).floor() - 1.0;
            let count = (((side - 1) as f64 * step) / FINE).ceil() as usize + 5;
            around.clear();
            for j in 0..count as i64 {
                around.extend((0..count as i64).map(|i| self.fine(i0 as i64 + i, j0 as i64 + j)));
            }
            if around.iter().any(|&v| v != 0.0) {
                spread(around, count, count, (x0 - data.x0) / FINE - i0, (z0 - data.z0) / FINE - j0, step / FINE);
            }
        }
        for ((slope, &x), &z) in s.slope.iter_mut().zip(&*gx).zip(&*gz) {
            let (x, z) = (f64::from(x), f64::from(z));
            *slope = (x * x + z * z).sqrt() as f32;
        }
    }

    /// Bumps, ribs of rock and terraced fields that are too small for the map data.
    fn add_detail(&self, s: &mut Survey, grain: f64, scratch: &mut Scratch) {
        let Survey { x0, z0, step, side, .. } = *s;
        if grain > 32.0 {
            // None of it is that large.
            return;
        }
        let data = &self.data;
        let frame = Frame { x0, z0, step, side };
        let Scratch { gx, gz, crops, wet, fine, across, gullies, noises, .. } = scratch;
        let (i0, j0) = (((x0 - data.x0) / FINE).floor(), ((z0 - data.z0) / FINE).floor());
        let count = (((side - 1) as f64 * step) / FINE).ceil() as usize + 2;
        // Shares of cropland and of water at each fine sample, blended in between.
        let small = step <= 16.0;
        let (mut any_crop, mut any_wet) = (false, false);
        if small {
            for list in [&mut *crops, &mut *wet, &mut *fine] {
                list.clear();
            }
            for j in 0..count {
                for i in 0..count {
                    let (x, z) = (data.x0 + (i0 + i as f64) * FINE, data.z0 + (j0 + j as f64) * FINE);
                    let c = self.cover_at(x, z);
                    let town = self.settled(x, z);
                    let crop = if c == Cover::Crops || farmed(x, z, c, town) { 1.0 } else if c == Cover::Built || town > 0.0 { 0.35 } else { 0.0 };
                    let water = c == Cover::Water || self.lake_at(x, z) > -1e6;
                    any_crop |= crop > 0.0;
                    any_wet |= water;
                    crops.push(crop);
                    wet.push(if water { 1.0 } else { 0.0 });
                    fine.push(self.known(i0 as i64 + i as i64, j0 as i64 + j as i64) as f32);
                }
            }
            across.clear();
            across.extend((0..side).map(|i| {
                let u = (frame.x(i) - data.x0) / FINE - i0;
                let whole = u.floor().min(count as f64 - 2.0);
                (whole as usize, u - whole)
            }));
        }
        for (gully, (scale, seed)) in gullies.iter_mut().zip([(0.0098, 300), (0.0213, 301), (0.047, 302), (0.107, 303)]) {
            gully.aim(frame, scale, seed);
        }
        let of = [(0.0083, 309), (0.029, 310), (0.017, 308), (0.131, 304), (0.31, 305), (0.71, 306), (0.012, 307)];
        for (noise, (scale, seed)) in noises.iter_mut().zip(of) {
            noise.aim(frame, scale, seed);
        }
        let [cliffs, ribs, layers, bumps, stones, grit, steps] = noises;
        for j in 0..side {
            let z = frame.z(j);
            let v = (z - data.z0) / FINE - j0;
            let below = v.floor().min(count as f64 - 2.0);
            let (row, g) = (below as usize * count, v - below);
            let blend = |values: &[f32], i: usize| {
                let (c, f) = across[i];
                let (a, b) = (&values[row + c..row + c + 2], &values[row + c + count..row + c + count + 2]);
                let [a0, a1, b0, b1] = [a[0], a[1], b[0], b[1]].map(f64::from);
                (a0 * (1.0 - f) + a1 * f) * (1.0 - g) + (b0 * (1.0 - f) + b1 * f) * g
            };
            for i in 0..side {
                let k = j * side + i;
                let steep = f64::from(s.slope[k]);
                let crop = if any_crop { blend(crops, i) } else { 0.0 };
                let water = if any_wet { blend(wet, i) } else { 0.0 };
                let rough = ((steep - 0.1) / 0.55).clamp(0.0, 1.0) * (1.0 - water) * (1.0 - crop * 0.8);
                let base = f64::from(s.height[k]);
                let mut h = 0.0;
                if rough > 0.01 {
                    // Water cuts gullies straight down every slope, and smaller ones into the sides of those.
                    let (mut gx, mut gz) = (f64::from(gx[k]), f64::from(gz[k]));
                    let mut cut = |gully: &mut Gully, scale: f64, deep: f64| {
                        let furrow = gully.at(i, j, gx, gz);
                        let tall = (deep * rough) / scale;
                        h += furrow.h * tall;
                        gx += furrow.x * tall * scale;
                        gz += furrow.z * tall * scale;
                    };
                    let known = if small { blend(fine, i) } else { 0.0 };
                    let [a, b, c, d] = gullies;
                    if known < 0.99 {
                        cut(a, 0.0098, 0.055 * (1.0 - known));
                    }
                    if grain <= 16.0 {
                        cut(b, 0.0213, 0.05);
                    }
                    if grain <= 8.0 {
                        cut(c, 0.047, 0.042);
                    }
                    if grain <= 4.0 {
                        cut(d, 0.107, 0.032);
                    }
                    // Bare rock breaks along its layers.
                    if grain <= 4.0 && steep > 0.8 {
                        let cliff = ((steep - 0.8) / 0.4).clamp(0.0, 1.0) * smoothstep(0.5, 0.78, cliffs.at(i, j) * 0.7 + ribs.at(i, j) * 0.45);
                        if cliff > 0.0 {
                            let even = (base + h) * 0.21 + (frame.x(i) * 0.6 - z * 0.8) * 0.034 + (layers.at(i, j) - 0.5) * 3.4;
                            // No two layers are equally thick.
                            let at = even + value_noise(even * 0.61, 7.3, 317) * 1.9;
                            let part = at - at.floor();
                            let step3 = if part < 0.6 { part * 0.45 } else { 0.27 + (part - 0.6) * 1.825 };
                            h += (step3 - part) * 4.76 * cliff * 0.7;
                        }
                    }
                }
                let land = 1.0 - water;
                if grain <= 4.0 {
                    h += (bumps.at(i, j) - 0.5) * (0.08 + 0.95 * rough) * land;
                }
                if grain <= 2.0 {
                    h += (stones.at(i, j) - 0.5) * (0.05 + 0.42 * rough) * land;
                }
                if grain <= 1.0 {
                    h += (grit.at(i, j) - 0.5) * (0.03 + 0.14 * rough) * land;
                }
                h += base;
                // Farmers cut steps into every slope that they plough.
                if crop > 0.02 && grain <= 2.0 {
                    let share = smoothstep(0.35, 0.7, crop) * smoothstep(0.06, 0.13, steep) * (1.0 - smoothstep(0.55, 0.8, steep));
                    if share > 0.0 {
                        let rise = 1.5;
                        let at = h / rise + (steps.at(i, j) - 0.5) * 1.4;
                        let part = at - at.floor();
                        let stepped = if part < 0.74 { part * 0.13 } else { 0.0962 + ((part - 0.74) / 0.26) * 0.9038 };
                        h += (stepped - part) * rise * share;
                        s.terraced[k] = share as f32;
                    }
                }
                s.height[k] = h as f32;
            }
        }
    }

    /// Sinks a bed for each river and slopes the land down to it.
    fn carve_rivers(&self, s: &mut Survey, scratch: &mut Scratch) {
        let Survey { x0, z0, step, side, .. } = *s;
        let frame = Frame { x0, z0, step, side };
        let extent = (side - 1) as f64 * step;
        let most = 60.0 + BANKS;
        let Scratch { streams, pieces, .. } = scratch;
        self.river_index.within(x0 - most, z0 - most, x0 + extent + most, z0 + extent + most, pieces);
        if pieces.is_empty() {
            return;
        }
        // Only samples with a shore are read, so whatever an earlier survey left behind does no harm.
        if streams.len() < side * side {
            streams.resize(side * side, Stream::default());
        }
        let mut touched = (side, 0);
        for &piece in &*pieces {
            let (r, a) = (&self.data.rivers[line_of(piece)], sample_of(piece));
            let pair = |v: &[f32]| (f64::from(v[a]), f64::from(v[a + 1]));
            let (ax, az, bx, bz) = (r.x[a], r.z[a], r.x[a + 1], r.z[a + 1]);
            let ((half0, half1), (bed0, bed1), (level0, level1)) = (pair(&r.half), pair(&r.bed), (r.level[a], r.level[a + 1]));
            let reach = bed0.max(bed1) + BANKS;
            let columns = span(ax.min(bx) - reach, ax.max(bx) + reach, x0, step, side);
            let rows = span(az.min(bz) - reach, az.max(bz) + reach, z0, step, side);
            if columns.is_empty() || rows.is_empty() {
                continue;
            }
            touched = (rows.start.min(touched.0), rows.end.max(touched.1));
            let (dx, dz) = (bx - ax, bz - az);
            let length2 = or_one(dx * dx + dz * dz);
            for j in rows {
                let pz = frame.z(j) - az;
                for i in columns.clone() {
                    let px = frame.x(i) - ax;
                    let t = ((px * dx + pz * dz) / length2).clamp(0.0, 1.0);
                    let (ex, ez) = (px - dx * t, pz - dz * t);
                    let d2 = ex * ex + ez * ez;
                    if d2 > reach * reach {
                        continue;
                    }
                    let d = d2.sqrt();
                    let half = half0 + (half1 - half0) * t;
                    let k = j * side + i;
                    let gap = d - half;
                    if gap >= f64::from(s.shore[k]) {
                        continue;
                    }
                    let bed = bed0 + (bed1 - bed0) * t;
                    s.shore[k] = gap as f32;
                    s.bank[k] = (d - bed) as f32;
                    streams[k] = Stream { level: (level0 + (level1 - level0) * t) as f32, half: half as f32, bed: bed as f32 };
                }
            }
        }
        for j in touched.0..touched.1 {
            for i in 0..side {
                let k = j * side + i;
                if f64::from(s.shore[k]) >= FAR {
                    continue;
                }
                let Stream { level, half, bed } = streams[k];
                let water = level;
                let (level, half, bed) = (f64::from(level), f64::from(half), f64::from(bed));
                let (x, z) = (frame.x(i), frame.z(j));
                if step <= 8.0 {
                    // Shores wander, and the water squeezes past bars of stones.
                    let wander = (value_noise(x * 0.021, z * 0.021, 312) - 0.5) * 0.9 + (value_noise(x * 0.067, z * 0.067, 313) - 0.5) * 0.35;
                    s.shore[k] = (f64::from(s.shore[k]) + wander * half * 0.9) as f32;
                    s.bank[k] = (f64::from(s.bank[k]) + wander * bed * 0.35) as f32;
                    let edge = f64::from(s.shore[k]) - 0.4;
                    if f64::from(s.bank[k]) > edge {
                        s.bank[k] = edge as f32;
                    }
                }
                let (gap, out) = (f64::from(s.shore[k]), f64::from(s.bank[k]));
                if gap < 6.0 {
                    s.water[k] = water;
                }
                let h = if gap < 0.0 {
                    // Deepest in the middle, by about a tenth of the width.
                    let f = 1.0 + gap / half;
                    level - (0.35 + half * 0.11) * (1.0 - f * f) - 0.06
                } else if out < 0.0 {
                    let f = gap / (bed - half).max(0.5);
                    level - 0.06 + f * 0.75 + if step <= 4.0 { (value_noise(x * 0.09, z * 0.09, 311) - 0.42) * 0.55 * (gap * 0.4).min(1.0) } else { 0.0 }
                } else {
                    let fade = (out / 3.0).min(1.0);
                    let h = f64::from(s.height[k]).min(level + 0.7 + out * 1.7 + out * out * 0.06);
                    h.max(level + 0.7 - out * 0.05 * fade)
                };
                s.height[k] = h as f32;
            }
        }
    }

    /// Lays roads over the ground: level where they run, cut into the hill on one side and built up on the other.
    fn cut_roads(&self, s: &mut Survey, grain: f64, open: &[OpenTunnel], scratch: &mut Scratch) {
        let Survey { x0, z0, step, side, .. } = *s;
        let frame = Frame { x0, z0, step, side };
        let extent = (side - 1) as f64 * step;
        let most = 19.0 + EARTHWORKS + ROAD_STEP;
        let Scratch { cuts, meetings, pieces, .. } = scratch;
        self.road_index.within(x0 - most, z0 - most, x0 + extent + most, z0 + extent + most, pieces);
        let (Some(&first), Some(&last)) = (pieces.first(), pieces.last()) else { return };
        cuts.clear();
        cuts.resize(side * side, UNCUT);
        // Pieces come road by road, so each road can add its share to places where several meet.
        let several = line_of(first) != line_of(last);
        if several {
            meetings.clear();
            meetings.resize(side * side, UNMET);
        }
        // Rows that the road being laid has touched, and that any road has.
        let (mut touched, mut all) = ((side, 0), (side, 0));
        let mut laying = line_of(first);
        for &piece in &*pieces {
            let l = line_of(piece);
            if several && l != laying {
                add_shares(&mut meetings[touched.0.min(touched.1) * side..touched.1 * side]);
                touched = (side, 0);
                laying = l;
            }
            let r = &self.roads[l];
            let a = sample_of(piece);
            let b = a + 1;
            let (ax, az, bx, bz) = (r.x[a], r.z[a], r.x[b], r.z[b]);
            let inside = r.built[a] == Built::Tunnel || r.built[b] == Built::Tunnel;
            let bridge = r.built[a] == Built::Bridge && r.built[b] == Built::Bridge;
            let carved = inside && open.iter().any(|o| o.road == l && a + 1 >= o.from && b <= o.to + 1);
            let pair = |v: &[f32]| (f64::from(v[a]), f64::from(v[b]));
            let ((level0, level1), (lay0, lay1), (paved0, paved1)) = (pair(&r.level), pair(&r.lay), pair(&r.paved));
            let reach = level0.max(level1) + lay0.abs().max(lay1.abs()) + if inside { 1.5 } else { EARTHWORKS };
            let columns = span(ax.min(bx) - reach, ax.max(bx) + reach, x0, step, side);
            let rows = span(az.min(bz) - reach, az.max(bz) + reach, z0, step, side);
            if columns.is_empty() || rows.is_empty() {
                continue;
            }
            touched = (rows.start.min(touched.0), rows.end.max(touched.1));
            all = (touched.0.min(all.0), touched.1.max(all.1));
            let ((steep0, steep1), (bank0, bank1), (drift0, drift1), (bend0, bend1)) = (pair(&r.steep), pair(&r.bank), pair(&r.drift), pair(&r.bend));
            let (y0, y1, median) = (r.y[a], r.y[b], f64::from(r.median[a]));
            let is_bridge = |i: Option<usize>| i.and_then(|i| r.built.get(i)) == Some(&Built::Bridge);
            // Whether the road goes on as a bridge before and after this piece, and whether its own ends lie on one.
            let (goes_on, ends) = ([is_bridge(a.checked_sub(1)), is_bridge(Some(b + 1))], [is_bridge(Some(a)), is_bridge(Some(b))]);
            let (dx, dz) = (bx - ax, bz - az);
            let length = or_one((dx * dx + dz * dz).sqrt());
            let (hx, hz) = (dx / length, dz / length);
            let bulge = (bend0 + bend1) * 0.25 * length * length;
            for j in rows {
                let pz = frame.z(j) - az;
                for i in columns.clone() {
                    let px = frame.x(i) - ax;
                    let raw = px * hx + pz * hz;
                    let t = (raw / length).clamp(0.0, 1.0);
                    // Banks slope down below the ends of a bridge, and the space cleared for its deck stops there.
                    let beyond = if raw < 0.0 { -raw } else if raw > length { raw - length } else { 0.0 };
                    let mut spill = false;
                    if beyond > 0.0 {
                        let end = usize::from(raw >= 0.0);
                        if !bridge {
                            spill = ends[end];
                        } else if !goes_on[end] {
                            continue;
                        }
                    }
                    // Where the road bends at the end of a bridge, a wedge belongs to neither piece. It is laid as road, just
                    // under the deck.
                    let wedge = if spill && beyond < WEDGE { ((y1 - y0) / length) * (if raw < 0.0 { raw } else { raw - length }) - 0.03 } else { 0.0 };
                    if wedge != 0.0 {
                        spill = false;
                    }
                    let (ex, ez) = (px - dx * t, pz - dz * t);
                    let d2 = ex * ex + ez * ez;
                    if d2 > (reach + 1.0) * (reach + 1.0) {
                        continue;
                    }
                    // The true road bows a little away from the straight line between samples.
                    let left = px * hz - pz * hx;
                    let bowed = left + bulge * t * (1.0 - t);
                    let d = d2.sqrt() + if left > 0.0 { bowed - left } else { left - bowed };
                    let k = j * side + i;
                    let edge = d - (paved0 + (paved1 - paved0) * t);
                    let lay = (lay0 + (lay1 - lay0) * t) * if left > 0.0 { 1.0 } else { -1.0 };
                    let level = level0 + (level1 - level0) * t + lay.max(0.0);
                    let out = (d - level).max(0.0);
                    let lateral = if left > 0.0 { d } else { -d };
                    let mut y = y0 + (y1 - y0) * t + wedge;
                    let steep = steep0 + (steep1 - steep0) * t;
                    let cut = &mut cuts[k];
                    if spill {
                        let aways = (left.abs() - level).max(0.0);
                        let o = (aways * aways + beyond * beyond).sqrt();
                        let low = y - 1.3 - o * (0.7 + steep * 1.1) - o * o * 0.05;
                        if low > f64::from(cut.low) {
                            cut.low = low as f32;
                        }
                        continue;
                    }
                    // The hill above a tunnel is left alone.
                    if inside && !carved {
                        continue;
                    }
                    let (mut low, mut high);
                    if bridge {
                        // Another road that meets this one here on the same level keeps its own ground.
                        let near = f64::from(cut.near_low);
                        if s.gap[k] < 0.0 && s.road[k] != l as i16 && near > -1e8 && (near - y).abs() < 2.5 {
                            continue;
                        }
                        // Keep the land clear of the deck.
                        low = -1e9;
                        high = y - 1.3 + out * 1.2 + out * out * 0.12;
                    } else {
                        y += lateral.max(-level).min(level) * (bank0 + (bank1 - bank0) * t);
                        // Kerbs hold a raised bed between the carriageways.
                        if median > 0.9 && d < median - 0.25 {
                            y += 0.24;
                        }
                        // Rounded where the level ground ends, because a sharp fold would show the grid as teeth.
                        let bent = (out * out) / (out + 0.9);
                        low = y - bent * (0.45 + steep * 1.75) - out * out * 0.1;
                        high = y + bent * (0.55 + steep * 1.95) + out * out * 0.1;
                        // Ploughs leave walls of snow, which fall away again on the valley side.
                        let drift = drift0 + (drift1 - drift0) * t;
                        if drift > 0.05 && out > 0.0 {
                            let face = (out / 1.3).min(1.0);
                            let wall = y + drift * face * face * (3.0 - 2.0 * face) - (out - 2.6).max(0.0) * 0.85;
                            low = low.max(wall);
                            high = high.max(wall);
                        }
                    }
                    if low > f64::from(cut.low) {
                        cut.low = low as f32;
                    }
                    if high < f64::from(cut.high) {
                        cut.high = high as f32;
                    }
                    if several && !bridge && edge < BLEND && edge < f64::from(meetings[k].edge) {
                        meetings[k].edge = edge as f32;
                        meetings[k].top = y as f32;
                    }
                    if edge < f64::from(s.gap[k]) {
                        s.gap[k] = edge as f32;
                        s.aside[k] = lateral as f32;
                        s.along[k] = ((a as f64 + t) * ROAD_STEP) as f32;
                        s.road[k] = l as i16;
                        cut.near_low = low as f32;
                        cut.near_high = high as f32;
                    }
                }
            }
        }
        if several {
            add_shares(&mut meetings[touched.0.min(touched.1) * side..touched.1 * side]);
        }
        if grain > 16.0 {
            return;
        }
        for j in all.0..all.1 {
            for i in 0..side {
                let k = j * side + i;
                let cut = cuts[k];
                if cut.low < -1e8 && cut.high > 1e8 {
                    continue;
                }
                let (low, high) = (f64::from(cut.low), f64::from(cut.high));
                let mut h = f64::from(s.height[k]);
                h = if low <= high { h.max(low).min(high) } else { (low + high) / 2.0 };
                let l = s.road[k];
                // The nearest road always gets its own level ground.
                if l >= 0 {
                    h = h.max(f64::from(cut.near_low)).min(f64::from(cut.near_high));
                }
                // Roads that meet run into each other without a step.
                if several && cut.near_low > -1e8 {
                    let m = meetings[k];
                    if m.share > 0.0 && m.utmost > m.least && f64::from(m.utmost) - f64::from(m.least) < 1.2 {
                        h = f64::from(m.mean) / f64::from(m.share);
                    }
                }
                let gap = f64::from(s.gap[k]);
                if l >= 0 && grain <= 1.0 && gap < 2.5 {
                    let r = &self.roads[l as usize];
                    let a = (js_round(f64::from(s.along[k]) / ROAD_STEP) as usize).min(r.count - 1);
                    if r.built[a] == Built::Open {
                        h += wear(r.kind[a], frame.x(i), frame.z(j), gap, f64::from(s.aside[k]).abs());
                    }
                }
                s.height[k] = h as f32;
            }
        }
    }
}

/// Grass near a village is mostly terraced fields.
fn farmed(x: f64, z: f64, cover: Cover, town: f64) -> bool {
    town > -1.0 && town <= 0.0 && matches!(cover, Cover::Grass | Cover::Shrub) && value_noise(x * 0.0072, z * 0.0072, 343) > 0.4
}

/// Adds what the road that has just been laid wants to the shares of all roads.
fn add_shares(meetings: &mut [Meeting]) {
    for m in meetings {
        let edge = f64::from(m.edge);
        if edge >= BLEND {
            continue;
        }
        let w = (BLEND - edge) * (BLEND - edge);
        m.share = (f64::from(m.share) + w) as f32;
        m.mean = (f64::from(m.mean) + w * f64::from(m.top)) as f32;
        m.least = m.least.min(m.top);
        m.utmost = m.utmost.max(m.top);
        m.edge = FAR as f32;
    }
}

/// Unevenness that weather and lorries leave in a road.
fn wear(kind: RoadKind, x: f64, z: f64, gap: f64, across: f64) -> f64 {
    if kind.divided() {
        return 0.0;
    }
    if kind <= RoadKind::Hill {
        let inside = smoothstep(0.4, -0.3, gap);
        let hill = kind == RoadKind::Hill;
        // Potholes come in bad stretches.
        let bad = smoothstep(0.62, 0.78, value_noise(x * 0.011, z * 0.011, 321)) * if hill { 1.0 } else { 0.5 };
        let hole = smoothstep(0.7, 0.85, value_noise(x * 0.42, z * 0.42, 322));
        return (-0.09 * hole * bad + (value_noise(x * 0.21, z * 0.21, 323) - 0.5) * 0.045 * if hill { 1.0 } else { 0.6 }) * inside;
    }
    let bumps = (value_noise(x * 0.33, z * 0.33, 324) - 0.5) * 0.16 + (value_noise(x * 0.77, z * 0.77, 325) - 0.5) * 0.09;
    // Wheels wear two lines into soft ground.
    let track = kind == RoadKind::Track;
    let rut = if track { smoothstep(0.42, 0.1, (across - 0.82).abs()) * -0.09 } else { 0.0 };
    (bumps * if track { 1.15 } else { 1.0 } + rut) * smoothstep(1.2, 0.0, gap)
}
