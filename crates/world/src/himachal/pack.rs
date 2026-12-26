//! The file that the Himachal world is rebuilt from: real heights and land cover on a coarse grid, finer ones near the
//! roads, and the lines of roads and rivers. The bake tool of the original writes it, and the game reads it.
use std::io::Read;
use std::sync::Arc;

use anyhow::{bail, Context, Result};

use crate::noise::js_round;

/// Metres between samples of the coarse grid, and of the fine blocks near roads.
pub const COARSE: f64 = 64.0;
pub const FINE: f64 = 16.0;
/// Fine samples along one side of a block, which is 1,024 m.
pub const BLOCK: usize = 64;
pub const BLOCK_SIZE: f64 = 1024.0;
/// Metres per stored step of height.
const COARSE_UNIT: f64 = 1.0 / 40.0;
const FINE_UNIT: f64 = 1.0 / 10.0;

pub const FORMAT: i64 = 1;

/// Kinds of road, widest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RoadKind {
    Expressway = 0,
    FourLane = 1,
    Highway = 2,
    Hill = 3,
    Rough = 4,
    Track = 5,
}
pub type RoadKindId = RoadKind;

impl RoadKind {
    /// Whether the two directions run on carriageways of their own.
    #[inline]
    pub fn divided(self) -> bool {
        self <= Self::FourLane
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Built {
    Open = 0,
    Bridge = 1,
    Tunnel = 2,
}
pub type BuiltId = Built;

/// A sample of a road, by the number of the road.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoadSample {
    pub road: usize,
    pub sample: usize,
}

/// A road or trail, sampled at even spacing.
#[derive(Clone, Debug, PartialEq)]
pub struct RoadData {
    pub id: String,
    pub name: String,
    pub x: Vec<f64>,
    pub z: Vec<f64>,
    pub y: Vec<f64>,
    pub kind: Vec<RoadKind>,
    pub built: Vec<Built>,
    /// Real kilometres from the start of the road.
    pub km: Vec<f32>,
    /// Road and sample that each end joins, if any.
    pub start: Option<RoadSample>,
    pub end: Option<RoadSample>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RiverData {
    pub name: String,
    pub x: Vec<f64>,
    pub z: Vec<f64>,
    /// Height of the water.
    pub level: Vec<f64>,
    /// Half the width of the water, and of the stony bed around it.
    pub half: Vec<f32>,
    pub bed: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LakeData {
    pub level: f64,
    /// Runs of rows as [z, from x, to x], on the fine grid.
    pub rows: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    City,
    Town,
    Village,
    Sight,
    Pass,
}

impl PlaceKind {
    /// The word that the world file uses.
    pub const fn name(self) -> &'static str {
        match self {
            Self::City => "city",
            Self::Town => "town",
            Self::Village => "village",
            Self::Sight => "sight",
            Self::Pass => "pass",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [Self::City, Self::Town, Self::Village, Self::Sight, Self::Pass].into_iter().find(|k| k.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceData {
    pub name: String,
    pub kind: PlaceKind,
    pub x: f64,
    pub z: f64,
    /// Where the road passes closest, as road and sample.
    pub road: usize,
    pub sample: usize,
}

/// The blocks of the fine grid that were kept, by number: block row times blocks across plus block column. A flat table
/// takes the place of the original's map, because every sample of every survey asks it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocks {
    /// Slot of each block, or -1.
    slots: Vec<i32>,
    /// Numbers of the kept blocks, in the order of the file.
    pub numbers: Vec<usize>,
    /// `BLOCK * BLOCK` samples for each kept block.
    heights: Vec<f32>,
    land: Vec<u8>,
}

/// One block of the fine grid, row-major by z then x.
#[derive(Clone, Copy, Debug)]
pub struct Block<'a> {
    pub heights: &'a [f32],
    pub land: &'a [u8],
}

const CELLS: usize = BLOCK * BLOCK;

impl Blocks {
    fn new(numbers: Vec<usize>, heights: Vec<f32>, land: Vec<u8>) -> Self {
        let mut slots = vec![-1; numbers.iter().max().map_or(0, |n| n + 1)];
        for (slot, &n) in numbers.iter().enumerate() {
            slots[n] = slot as i32;
        }
        Self { slots, numbers, heights, land }
    }

    /// Where the samples of a block start, or None where it was not kept.
    #[inline]
    pub(crate) fn start(&self, number: i64) -> Option<usize> {
        // A negative number becomes a huge one, which the table does not hold either.
        match self.slots.get(number as usize) {
            Some(&slot) if slot >= 0 => Some(slot as usize * CELLS),
            _ => None,
        }
    }

    #[inline]
    pub fn has(&self, number: i64) -> bool {
        self.start(number).is_some()
    }

    pub fn get(&self, number: i64) -> Option<Block<'_>> {
        self.start(number).map(|at| Block { heights: &self.heights[at..at + CELLS], land: &self.land[at..at + CELLS] })
    }

    pub fn len(&self) -> usize {
        self.numbers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.numbers.is_empty()
    }

    #[inline]
    pub(crate) fn heights(&self) -> &[f32] {
        &self.heights
    }

    #[inline]
    pub(crate) fn land(&self) -> &[u8] {
        &self.land
    }
}

#[derive(Clone, Debug)]
pub struct WorldData {
    pub version: u32,
    pub x0: f64,
    pub z0: f64,
    /// Samples of the coarse grid.
    pub width: usize,
    pub height: usize,
    pub heights: Vec<f32>,
    pub land: Vec<u8>,
    pub blocks: Blocks,
    pub blocks_across: usize,
    /// Shared with the `RoadLine` that `Land` makes of each.
    pub roads: Vec<Arc<RoadData>>,
    pub rivers: Vec<RiverData>,
    pub lakes: Vec<LakeData>,
    pub places: Vec<PlaceData>,
}

/// Metres between the samples of a road, and of a river.
pub const ROAD_STEP: f64 = 4.0;
pub const RIVER_STEP: f64 = 16.0;

/// Grows as numbers are written. All of them are whole, and most are small.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

const fn zig(v: i64) -> i64 {
    if v < 0 { -v * 2 - 1 } else { v * 2 }
}

impl Writer {
    /// Small numbers of either sign take one byte.
    fn whole(&mut self, v: i64) {
        let mut u = zig(v);
        while u >= 128 {
            self.bytes.push((u % 128 + 128) as u8);
            u /= 128;
        }
        self.bytes.push(u as u8);
    }

    /// Two streams of bytes for each list, because the high halves are nearly all alike.
    fn planes(&mut self, values: &[i32]) {
        self.bytes.extend(values.iter().map(|&v| zig(i64::from(v)) as u8));
        self.bytes.extend(values.iter().map(|&v| (zig(i64::from(v)) >> 8) as u8));
    }

    /// Slowly changing numbers, stored as how much their change changes.
    fn smooth(&mut self, values: impl ExactSizeIterator<Item = f64>, unit: f64) {
        let (mut a, mut b) = (0, 0);
        self.whole(values.len() as i64);
        for v in values {
            let v = js_round(v / unit) as i64;
            self.whole(v - 2 * a + b);
            b = a;
            a = v;
        }
    }

    /// Long stretches of the same value.
    fn runs(&mut self, values: impl ExactSizeIterator<Item = u8>) {
        self.whole(values.len() as i64);
        let mut run: Option<(u8, i64)> = None;
        for v in values {
            match &mut run {
                Some((of, n)) if *of == v => *n += 1,
                _ => {
                    if let Some((of, n)) = run.replace((v, 1)) {
                        self.whole(i64::from(of));
                        self.whole(n);
                    }
                }
            }
        }
        if let Some((of, n)) = run {
            self.whole(i64::from(of));
            self.whole(n);
        }
    }

    fn text(&mut self, value: &str) {
        self.whole(value.len() as i64);
        self.bytes.extend(value.as_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn raw(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.bytes.split_at_checked(n).context("The world file ends too early")?;
        self.bytes = rest;
        Ok(head)
    }

    #[inline]
    fn whole(&mut self) -> Result<i64> {
        let (mut u, mut shift) = (0_i64, 0);
        loop {
            let (&b, rest) = self.bytes.split_first().context("The world file ends too early")?;
            self.bytes = rest;
            u |= i64::from(b & 127) << shift;
            if b < 128 {
                break;
            }
            shift += 7;
            if shift > 56 {
                bail!("A number in the world file is too large");
            }
        }
        Ok(if u & 1 == 1 { -((u + 1) / 2) } else { u / 2 })
    }

    fn count(&mut self) -> Result<usize> {
        let n = self.whole()?;
        // Every item takes at least a byte, except in runs, which nothing this long is made of.
        usize::try_from(n).ok().filter(|&n| n < 1 << 28).context("A list in the world file has an impossible length")
    }

    fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        (0..self.count()?).map(|_| each(self)).collect()
    }

    fn planes(&mut self, n: usize) -> Result<Vec<i32>> {
        let (low, high) = (self.raw(n)?, self.raw(n)?);
        Ok(low
            .iter()
            .zip(high)
            .map(|(&l, &h)| {
                let v = i32::from(l) | i32::from(h) << 8;
                if v & 1 == 1 { -((v + 1) >> 1) } else { v >> 1 }
            })
            .collect())
    }

    fn smooth(&mut self, unit: f64) -> Result<Vec<f64>> {
        let (mut a, mut b) = (0, 0);
        self.list(|r| {
            let v = r.whole()? + 2 * a - b;
            b = a;
            a = v;
            Ok(v as f64 * unit)
        })
    }

    fn runs<T: Copy>(&mut self, of: impl Fn(i64) -> Option<T>) -> Result<Vec<T>> {
        let n = self.count()?;
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let v = of(self.whole()?).context("The world file holds an unknown kind of road")?;
            let run = self.count()?;
            if run == 0 || out.len() + run > n {
                bail!("A run in the world file has an impossible length");
            }
            out.resize(out.len() + run, v);
        }
        Ok(out)
    }

    fn text(&mut self) -> Result<String> {
        let n = self.count()?;
        Ok(String::from_utf8_lossy(self.raw(n)?).into_owned())
    }
}

/// What a sample is expected to be, from the ones before it. Only surprises are stored.
#[inline]
fn guess(values: &[i32], k: usize, width: usize) -> i32 {
    match (k % width > 0, k >= width) {
        (false, false) => 0,
        (false, true) => values[k - width],
        (true, false) => values[k - 1],
        (true, true) => values[k - 1] + values[k - width] - values[k - width - 1],
    }
}

fn quantised(values: &[f32], unit: f64) -> Vec<i32> {
    values.iter().map(|&v| js_round(f64::from(v) / unit) as i32).collect()
}

/// Packs a world into the format that `decode_world` reads, without compressing it.
pub fn encode_world(world: &WorldData) -> Vec<u8> {
    let mut w = Writer::default();
    for v in [FORMAT, i64::from(world.version), world.x0 as i64, world.z0 as i64, world.width as i64, world.height as i64, world.blocks_across as i64] {
        w.whole(v);
    }
    let heights = quantised(&world.heights, COARSE_UNIT);
    let surprises: Vec<i32> = (0..heights.len()).map(|k| heights[k] - guess(&heights, k, world.width)).collect();
    w.planes(&surprises);
    w.bytes.extend(&world.land);
    w.whole(world.blocks.len() as i64);
    let mut before = 0;
    for &number in &world.blocks.numbers {
        w.whole(number as i64 - before);
        before = number as i64;
    }
    for block in world.blocks.heights.chunks_exact(CELLS) {
        w.planes(&quantised(block, FINE_UNIT));
    }
    w.bytes.extend(&world.blocks.land);
    w.whole(world.roads.len() as i64);
    for r in &world.roads {
        w.text(&r.id);
        w.text(&r.name);
        for end in [r.start, r.end] {
            w.whole(end.map_or(-1, |e| e.road as i64));
            w.whole(end.map_or(-1, |e| e.sample as i64));
        }
        for v in [&r.x, &r.z, &r.y] {
            w.smooth(v.iter().copied(), 1.0 / 64.0);
        }
        w.smooth(r.km.iter().map(|&v| f64::from(v)), 1.0 / 32.0);
        w.runs(r.kind.iter().map(|&k| k as u8));
        w.runs(r.built.iter().map(|&b| b as u8));
    }
    w.whole(world.rivers.len() as i64);
    for r in &world.rivers {
        w.text(&r.name);
        w.smooth(r.x.iter().copied(), 1.0 / 16.0);
        w.smooth(r.z.iter().copied(), 1.0 / 16.0);
        w.smooth(r.level.iter().copied(), 1.0 / 32.0);
        w.smooth(r.half.iter().map(|&v| f64::from(v)), 1.0 / 16.0);
        w.smooth(r.bed.iter().map(|&v| f64::from(v)), 1.0 / 16.0);
    }
    w.whole(world.lakes.len() as i64);
    for l in &world.lakes {
        w.whole(js_round(l.level * 32.0) as i64);
        w.smooth(l.rows.iter().map(|&v| f64::from(v)), 1.0);
    }
    w.whole(world.places.len() as i64);
    for p in &world.places {
        w.text(&p.name);
        w.text(p.kind.name());
        for v in [p.x, p.z, p.road as f64, p.sample as f64] {
            w.whole(js_round(v) as i64);
        }
    }
    w.bytes
}

/// Reads a world from its unpacked bytes.
pub fn decode_world(bytes: &[u8]) -> Result<WorldData> {
    let mut r = Reader { bytes };
    let format = r.whole()?;
    if format != FORMAT {
        bail!("The world file has format {format}, not {FORMAT}");
    }
    let (version, x0, z0) = (r.whole()? as u32, r.whole()? as f64, r.whole()? as f64);
    let (width, height, blocks_across) = (r.count()?, r.count()?, r.count()?);
    if width < 2 || height < 2 || blocks_across == 0 || width.saturating_mul(height) > 1 << 28 {
        bail!("The world file has an impossible size of {width} by {height}");
    }
    let mut heights = r.planes(width * height)?;
    for k in 0..heights.len() {
        heights[k] += guess(&heights, k, width);
    }
    let heights = heights.iter().map(|&v| (f64::from(v) * COARSE_UNIT) as f32).collect();
    let land = r.raw(width * height)?.to_vec();
    let mut at = 0;
    let numbers = r.list(|r| {
        at += r.whole()?;
        usize::try_from(at).ok().filter(|&n| n < 1 << 24).context("The world file holds a block with an impossible number")
    })?;
    let mut fine = Vec::with_capacity(numbers.len() * CELLS);
    for _ in &numbers {
        fine.extend(r.planes(CELLS)?.iter().map(|&v| (f64::from(v) * FINE_UNIT) as f32));
    }
    let covers = r.raw(numbers.len() * CELLS)?.to_vec();
    let join = |r: &mut Reader| -> Result<Option<RoadSample>> {
        let (road, sample) = (r.whole()?, r.whole()?);
        Ok((road >= 0).then_some(RoadSample { road: road as usize, sample: sample as usize }))
    };
    let small = |v: Vec<f64>| v.into_iter().map(|v| v as f32).collect::<Vec<f32>>();
    let roads = r.list(|r| {
        Ok(Arc::new(RoadData {
            id: r.text()?,
            name: r.text()?,
            start: join(r)?,
            end: join(r)?,
            x: r.smooth(1.0 / 64.0)?,
            z: r.smooth(1.0 / 64.0)?,
            y: r.smooth(1.0 / 64.0)?,
            km: small(r.smooth(1.0 / 32.0)?),
            kind: r.runs(|v| [RoadKind::Expressway, RoadKind::FourLane, RoadKind::Highway, RoadKind::Hill, RoadKind::Rough, RoadKind::Track].get(v as usize).copied())?,
            built: r.runs(|v| [Built::Open, Built::Bridge, Built::Tunnel].get(v as usize).copied())?,
        }))
    })?;
    let rivers = r.list(|r| {
        Ok(RiverData {
            name: r.text()?,
            x: r.smooth(1.0 / 16.0)?,
            z: r.smooth(1.0 / 16.0)?,
            level: r.smooth(1.0 / 32.0)?,
            half: small(r.smooth(1.0 / 16.0)?),
            bed: small(r.smooth(1.0 / 16.0)?),
        })
    })?;
    let lakes = r.list(|r| Ok(LakeData { level: r.whole()? as f64 / 32.0, rows: r.smooth(1.0)?.into_iter().map(|v| v as i32).collect() }))?;
    let places = r.list(|r| {
        Ok(PlaceData {
            name: r.text()?,
            kind: PlaceKind::from_name(&r.text()?).context("The world file holds an unknown kind of place")?,
            x: r.whole()? as f64,
            z: r.whole()? as f64,
            road: r.count()?,
            sample: r.count()?,
        })
    })?;
    // Everything later indexes roads by these numbers without looking.
    let known = |road: usize, sample: usize| roads.get(road).is_some_and(|r| sample < r.x.len());
    let even = |r: &Arc<RoadData>| {
        let n = r.x.len();
        n >= 2 && [r.z.len(), r.y.len(), r.km.len(), r.kind.len(), r.built.len()] == [n; 5] && [r.start, r.end].into_iter().flatten().all(|j| known(j.road, j.sample))
    };
    let level = |r: &RiverData| [r.z.len(), r.level.len(), r.half.len(), r.bed.len()] == [r.x.len(); 4];
    if !roads.iter().all(even) || !rivers.iter().all(level) || !places.iter().all(|p| known(p.road, p.sample)) {
        bail!("The lines in the world file do not fit together");
    }
    Ok(WorldData { version, x0, z0, width, height, heights, land, blocks: Blocks::new(numbers, fine, covers), blocks_across, roads, rivers, lakes, places })
}

/// Reads a world from the file as it is on disk, gzipped or not.
pub fn unpack_world(file: &[u8]) -> Result<WorldData> {
    if !file.starts_with(&[0x1f, 0x8b]) {
        return decode_world(file);
    }
    let mut bytes = Vec::with_capacity(file.len() * 4);
    flate2::read::GzDecoder::new(file).read_to_end(&mut bytes).context("The world file cannot be unpacked")?;
    decode_world(&bytes)
}
