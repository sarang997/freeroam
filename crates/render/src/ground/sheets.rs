//! Keeps the sheets of ground around the player on the card, and has others made in the background.
use super::lod::{Key, Sheets, SHEET_LEVELS};
use super::upload;
use crate::core::{data_texture, Core};
use rayon::prelude::*;
use scenery::ground::tile_maker::{TileImage, TileMaker, COARSE_SIDES, CORNERS, FINE_SIDES, MIPS, TEXELS};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use wgpu::{self as w, TextureFormat as F};
use world::Land;

/// Sheets on the card at 1.1 MB each, and those among them with a road at 0.5 MB more.
const SLOTS: u32 = 144;
const ROADS: u32 = 56;
/// Sheets in the making at once, and how many a frame may put on the card.
const BUSY: usize = 6;
const ARRIVE: usize = 3;

pub struct Views {
    pub heights: w::TextureView,
    pub colour: w::TextureView,
    pub slope: w::TextureView,
    pub water: w::TextureView,
    pub ground: w::TextureView,
    pub kinds: w::TextureView,
    pub roads: w::TextureView,
}

struct Resident {
    slot: u32,
    road: Option<u32>,
    low: [f32; 4],
    high: [f32; 4],
    used: u64,
}

pub struct SheetStore {
    pub views: Views,
    /// In the order of `Views`.
    textures: [w::Texture; 7],
    maker: Arc<TileMaker>,
    /// Threads of its own, so that physics never waits behind a mountain.
    threads: rayon::ThreadPool,
    here: HashMap<Key, Resident>,
    free: Vec<u32>,
    free_roads: Vec<u32>,
    wanted: Vec<(Key, f64)>,
    busy: Vec<Key>,
    outbox: Sender<(Key, Box<TileImage>)>,
    inbox: Receiver<(Key, Box<TileImage>)>,
    frame: u64,
}

impl Sheets for SheetStore {
    fn ready(&mut self, key: Key, near: f64) -> bool {
        if let Some(r) = self.here.get_mut(&key) {
            r.used = self.frame;
            return true;
        }
        self.wanted.push((key, near));
        false
    }
}

impl SheetStore {
    pub fn new(core: &Core, land: Arc<Land>) -> Self {
        let mut maker = TileMaker::new(land);
        maker.flooded = true;
        maker.joined = true;
        let make = |label, format, side: usize, layers, mips: usize| data_texture(&core.device, label, format, [side as u32, side as u32, layers], mips as u32);
        let (heights, a) = make("sheet heights", F::Rg32Float, CORNERS, SLOTS, 1);
        let (colour, b) = make("sheet colour", F::Rgba8UnormSrgb, TEXELS, SLOTS, MIPS);
        let (slope, c) = make("sheet slope", F::Rgb10a2Unorm, TEXELS, SLOTS, MIPS);
        let (water, d) = make("sheet water", F::R8Unorm, TEXELS, SLOTS, MIPS);
        let (ground, e) = make("sheet ground", F::Rgba8Unorm, CORNERS, SLOTS, MIPS);
        let (kinds, f) = make("sheet kinds", F::Rgba8Unorm, CORNERS, SLOTS, MIPS);
        let (roads, g) = make("sheet roads", F::Rgba16Float, TEXELS, ROADS, 1);
        let (outbox, inbox) = channel();
        Self {
            views: Views { heights: a, colour: b, slope: c, water: d, ground: e, kinds: f, roads: g },
            textures: [heights, colour, slope, water, ground, kinds, roads],
            maker: Arc::new(maker),
            threads: rayon::ThreadPoolBuilder::new().num_threads(3).thread_name(|i| format!("ground {i}")).build().expect("threads for the ground"),
            here: HashMap::with_capacity(SLOTS as usize),
            free: (0..SLOTS).rev().collect(),
            free_roads: (0..ROADS).rev().collect(),
            wanted: vec![],
            busy: vec![],
            outbox,
            inbox,
            frame: 0,
        }
    }

    pub fn count(&self) -> (usize, usize) {
        (self.here.len(), self.busy.len() + self.wanted.len())
    }

    pub fn begin(&mut self) {
        self.frame += 1;
        self.wanted.clear();
    }

    /// Puts what has been made on the card.
    pub fn receive(&mut self, core: &Core) {
        for _ in 0..ARRIVE {
            let Ok((key, image)) = self.inbox.try_recv() else { return };
            self.busy.retain(|k| *k != key);
            self.store(core, key, &image);
        }
    }

    /// Has the most needed of the missing sheets made.
    pub fn ask(&mut self) {
        // Coarse ones first: finer ones cannot be shown without them.
        self.wanted.sort_by(|a, b| b.0 .0.cmp(&a.0 .0).then(a.1.total_cmp(&b.1)));
        for &(key, _) in &self.wanted {
            if self.busy.len() >= BUSY {
                return;
            }
            if self.busy.contains(&key) {
                continue;
            }
            self.busy.push(key);
            let (maker, outbox) = (self.maker.clone(), self.outbox.clone());
            self.threads.spawn(move || {
                let image = maker.make(key.0.into(), key.1, key.2);
                // Nobody listens any more once the game has ended.
                let _ = outbox.send((key, Box::new(image)));
            });
        }
    }

    pub fn make_all(&mut self, core: &Core) {
        let maker = &self.maker;
        let made: Vec<(Key, TileImage)> = self.wanted.par_iter().map(|&(k, _)| (k, maker.make(k.0.into(), k.1, k.2))).collect();
        for (key, image) in made {
            self.store(core, key, &image);
        }
    }

    fn store(&mut self, core: &Core, key: Key, image: &TileImage) {
        if self.here.contains_key(&key) {
            return;
        }
        while self.free.is_empty() || (image.road.is_some() && self.free_roads.is_empty()) {
            // The one unused for longest goes, and only one with a road if that is what is missing.
            let road = !self.free.is_empty();
            let oldest = self.here.iter().filter(|(_, r)| r.used + 1 < self.frame && (!road || r.road.is_some())).min_by_key(|(k, r)| (r.used, **k)).map(|(k, _)| *k);
            let Some(gone) = oldest.and_then(|k| self.here.remove(&k)) else { return };
            self.free.push(gone.slot);
            self.free_roads.extend(gone.road);
        }
        let Some(slot) = self.free.pop() else { return };
        let q = &core.queue;
        let [heights, colour, slope, water, ground, kinds, roads] = &self.textures;
        upload(q, heights, slot, 0, [CORNERS as u32; 2], 8, bytemuck::cast_slice(&image.heights));
        let sized = |texture: &w::Texture, sides: [usize; MIPS], texel: usize, bytes: &[u8]| {
            let mut from = 0;
            for (mip, side) in sides.into_iter().enumerate() {
                let count = side * side * texel;
                upload(q, texture, slot, mip as u32, [side as u32; 2], texel as u32, &bytes[from..from + count]);
                from += count;
            }
        };
        sized(colour, FINE_SIDES, 4, bytemuck::cast_slice(&image.colour));
        sized(slope, FINE_SIDES, 4, bytemuck::cast_slice(&image.slope));
        sized(water, FINE_SIDES, 1, &image.water);
        sized(ground, COARSE_SIDES, 4, bytemuck::cast_slice(&image.ground));
        sized(kinds, COARSE_SIDES, 4, bytemuck::cast_slice(&image.kinds));
        let road = image.road.as_ref().and_then(|texels| {
            let road = self.free_roads.pop()?;
            upload(q, roads, road, 0, [TEXELS as u32; 2], 8, bytemuck::cast_slice(texels));
            Some(road)
        });
        self.here.insert(key, Resident { slot, road, low: image.low, high: image.high, used: self.frame });
    }

    fn of_patch(&self, (level, x, z): Key) -> Option<&Resident> {
        (usize::from(level) < SHEET_LEVELS).then(|| self.here.get(&(level, x >> 1, z >> 1))).flatten()
    }

    /// The sheet that a patch lies on, and its road sheet, or −1.
    pub fn slots(&self, patch: Key) -> (i32, i32) {
        self.of_patch(patch).map_or((-1, -1), |r| (r.slot as i32, r.road.map_or(-1, |r| r as i32)))
    }

    pub fn range(&self, patch: Key) -> Option<(f32, f32)> {
        let quarter = ((patch.2 & 1) * 2 + (patch.1 & 1)) as usize;
        self.of_patch(patch).map(|r| (r.low[quarter], r.high[quarter]))
    }
}
