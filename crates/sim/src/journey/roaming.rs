//! A window of physics that follows a truck across a world far too large to load.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use rapier3d::prelude::{ColliderBuilder, ColliderHandle};
use rayon::prelude::*;
use world::{js_round, make_ground_tile, trunk_of, GameMap, GroundLookup, GroundTile, Land, OpenTunnel, Plant, SpawnPad, Surface, Vec3, PLANT_STRIDE, TILE};

use crate::physics::to_vector;
use crate::world::{ground_collider, obstacle_collider, Obstacle, ObstacleKind, SimWorld};

/// Tiles along one side of the window that physics can see.
const ACROSS: i32 = 6;
const HALF: i32 = ACROSS / 2;
/// Metres along one side of it.
pub const WINDOW: f64 = ACROSS as f64 * TILE;
/// Metres from the middle at which the window follows the truck.
const SLACK: f64 = TILE / 2.0 + 44.0;
/// Cells along a tile and along the window.
const SIDE: usize = TILE as usize;
const CELLS: usize = WINDOW as usize;
const STRIDE: usize = CELLS + 1;
/// Times that a tunnel is asked for, a fifth of a second apart, before its ground is made on the spot. Mouths open 144 m ahead.
const PATIENCE: u32 = 15;
/// Metres across a boulder that is worth steering around. Wheels roll over smaller ones.
const SMALL_ROCK: f64 = 0.42;
/// Tiles that may be in the making at the same time.
const ASKED: usize = 6;

/// A tile by its place in the world, in tiles.
type Key = (i32, i32);

/// Where tiles come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supply {
    /// They are made in the step that asks for them, at most one ahead of time in each. The same drive is always the same.
    Here,
    /// Other threads make them ahead of time. One that is needed and not there yet is still made on the spot.
    Background,
}

/// A tile with the shapes that physics needs, which take most of the time and can be made on any thread.
#[derive(Clone)]
struct Made {
    tile: Arc<GroundTile>,
    /// Water as the map has it: none on tarmac, where a bridge carries the road over it.
    water: Arc<[f32]>,
    ground: ColliderBuilder,
    obstacles: Option<ColliderBuilder>,
}

impl Made {
    fn new(land: &Land, (tx, tz): Key, open: &[OpenTunnel]) -> Self {
        let tile = make_ground_tile(land, tx, tz, open);
        let water = tile.water.iter().zip(&tile.surfaces).map(|(&water, &surface)| if surface == Surface::Tarmac as u8 { f32::NEG_INFINITY } else { water }).collect();
        // Shapes are kept close to the middle of their own tile, where their positions are exact.
        let middle = middle_of((tx, tz));
        let ground = ground_collider(&tile.heights, SIDE, TILE);
        let obstacles = obstacle_collider(tile.things.plants.chunks_exact(PLANT_STRIDE).filter_map(|plant| obstacle_of(plant, middle)));
        Self { tile: Arc::new(tile), water, ground, obstacles }
    }
}

/// The middle of a tile in the world.
fn middle_of((tx, tz): Key) -> Vec3 {
    Vec3::new((f64::from(tx) + 0.5) * TILE, 0.0, (f64::from(tz) + 0.5) * TILE)
}

/// The trunk or boulder of a plant that a truck can hit, measured from `middle`.
fn obstacle_of(plant: &[f32], middle: Vec3) -> Option<Obstacle> {
    let at = |k: usize| f64::from(plant[k]);
    let position = Vec3::new(at(0) - middle.x, at(1), at(2) - middle.z);
    let (height, half) = (at(3), at(4));
    let kind = Plant::from_f32(plant[5]);
    if kind == Plant::Boulder {
        return (height > SMALL_ROCK).then_some(Obstacle { kind: ObstacleKind::Rock, position, radius: (height + half) / 2.0 });
    }
    let radius = trunk_of(kind, height);
    (radius > 0.0).then_some(Obstacle { kind: ObstacleKind::Tree, position, radius })
}

/// A tile that physics has, and where its colliders belong in the world.
struct Placed {
    key: Key,
    tile: Arc<GroundTile>,
    colliders: Vec<(ColliderHandle, Vec3)>,
}

/// Tiles that are being made for other tunnels to be open, and how often anyone has asked for them.
struct Coming {
    open: Vec<OpenTunnel>,
    ticket: u32,
    tiles: BTreeMap<Key, Made>,
    most: usize,
    waited: u32,
}

/// What a thread sends back. The ticket says for which open tunnels it was made.
struct Delivery {
    ticket: u32,
    key: Key,
    made: Made,
}

/// Lets the physics world follow a truck. Physics only ever sees a window of a few hundred metres in coordinates of its
/// own, which also keeps positions exact however far away Delhi is. The middle of the window is `sim.origin`, always on
/// the corner of a tile.
pub struct Roaming {
    /// Goes up whenever the window moves.
    pub moves: u32,
    land: Arc<Land>,
    supply: Supply,
    made: BTreeMap<Key, Made>,
    /// In the order in which they were placed, so that the same drive always gives the same physics.
    placed: Vec<Placed>,
    /// Tiles that have joined the window or left it, for whoever shows them.
    news: Vec<(Arc<GroundTile>, bool)>,
    asked: BTreeSet<Key>,
    open: Vec<OpenTunnel>,
    /// The ticket of `open`, and the last one that was given out.
    ticket: u32,
    tickets: u32,
    coming: Option<Coming>,
    outbox: Sender<Delivery>,
    inbox: Receiver<Delivery>,
    /// Nothing is missing around the window, and nothing waits to be placed.
    idle: bool,
}

fn same(a: &[OpenTunnel], b: &[OpenTunnel]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.road == b.road && a.from == b.from)
}

/// The corner of a tile that is nearest to a place along one axis.
fn corner(v: f64) -> f64 {
    js_round(v / TILE) * TILE
}

fn tile_of(origin: (f64, f64)) -> Key {
    ((origin.0 / TILE) as i32, (origin.1 / TILE) as i32)
}

/// Every tile of the window, row by row.
fn window((ox, oz): Key) -> impl Iterator<Item = Key> {
    (-HALF..HALF).flat_map(move |b| (-HALF..HALF).map(move |a| (ox + a, oz + b)))
}

/// The same with the ring of tiles around it.
fn wider((ox, oz): Key) -> impl Iterator<Item = Key> {
    (-HALF - 1..=HALF).flat_map(move |b| (-HALF - 1..=HALF).map(move |a| (ox + a, oz + b)))
}

impl Roaming {
    /// A physics world around a place, and what lets it follow a truck from there.
    pub fn new(land: Arc<Land>, start: SpawnPad, supply: Supply) -> (Self, SimWorld) {
        let origin = (corner(start.x), corner(start.z));
        let map = GameMap {
            id: "himachal".to_owned(),
            version: land.data.version,
            roaming: true,
            size: WINDOW,
            cell_size: 1.0,
            cells: CELLS,
            heights: vec![0.0; STRIDE * STRIDE],
            spawns: vec![SpawnPad { x: start.x - origin.0, z: start.z - origin.1, yaw: start.yaw }],
            ground: GroundLookup::Window { surfaces: vec![0; CELLS * CELLS], water: vec![0.0; CELLS * CELLS] },
            ..GameMap::default()
        };
        let mut sim = SimWorld::new(map);
        sim.origin = origin;
        let (outbox, inbox) = channel();
        let mut roaming = Self {
            moves: 0,
            land,
            supply,
            made: BTreeMap::new(),
            placed: Vec::with_capacity(64),
            news: Vec::with_capacity(128),
            asked: BTreeSet::new(),
            open: Vec::new(),
            ticket: 0,
            tickets: 0,
            coming: None,
            outbox,
            inbox,
            idle: false,
        };
        roaming.renew(&mut sim);
        // Queries only see colliders once the broad phase has been built.
        sim.physics.step();
        (roaming, sim)
    }

    /// Tunnels whose inside is open at the moment.
    pub fn opened(&self) -> &[OpenTunnel] {
        &self.open
    }

    /// Every tile that physics has, for those who start listening late.
    pub fn tiles(&self) -> impl Iterator<Item = &Arc<GroundTile>> {
        self.placed.iter().map(|p| &p.tile)
    }

    /// Tiles that have joined the window (true) or left it (false) since the last call, in that order.
    pub fn take_news(&mut self) -> std::vec::Drain<'_, (Arc<GroundTile>, bool)> {
        self.news.drain(..)
    }

    /// Keeps a place in the window well inside it. Call this before physics moves anything. Gives how far everything else
    /// has to be moved along, if the window did.
    pub fn follow(&mut self, sim: &mut SimWorld, x: f64, z: f64) -> Option<(f64, f64)> {
        self.collect();
        if x.abs() < SLACK && z.abs() < SLACK {
            self.prepare(sim, x, z);
            return None;
        }
        Some(self.shift(sim, corner(x), corner(z)))
    }

    /// Puts the middle of the window at a new place, however far away. Trucks must be placed again afterwards.
    pub fn jump(&mut self, sim: &mut SimWorld, x: f64, z: f64) -> Option<(f64, f64)> {
        self.collect();
        let (dx, dz) = (corner(x) - sim.origin.0, corner(z) - sim.origin.1);
        (dx != 0.0 || dz != 0.0).then(|| self.shift(sim, dx, dz))
    }

    /// Opens the inside of tunnels, or closes them again. Call it over and over: where others make the ground, it goes on as
    /// it is until they are done, unless they take too long or it has to be `now`.
    pub fn set_open(&mut self, sim: &mut SimWorld, open: &[OpenTunnel], now: bool) {
        self.collect();
        if same(open, &self.open) {
            self.coming = None;
            return;
        }
        if self.supply == Supply::Background && !now {
            if !self.coming.as_ref().is_some_and(|c| same(&c.open, open)) {
                self.coming = Some(self.fetch(sim.origin, open));
            }
            if let Some(coming) = &mut self.coming {
                if coming.tiles.len() < coming.most {
                    coming.waited += 1;
                    if coming.waited < PATIENCE {
                        return;
                    }
                }
            }
        }
        let coming = self.coming.take().filter(|c| same(&c.open, open));
        for key in self.around(open) {
            self.made.remove(&key);
        }
        self.open.clear();
        self.open.extend_from_slice(open);
        self.asked.clear();
        if let Some(coming) = coming {
            self.ticket = coming.ticket;
            self.made.extend(coming.tiles);
        } else {
            self.tickets += 1;
            self.ticket = self.tickets;
        }
        self.renew(sim);
    }

    /// Asks for the tiles in reach that look different once other tunnels are open.
    fn fetch(&mut self, origin: (f64, f64), open: &[OpenTunnel]) -> Coming {
        self.tickets += 1;
        let ticket = self.tickets;
        let reach = WINDOW / 2.0 + TILE;
        let mut wanted = self.around(open);
        wanted.retain(|&key| {
            let middle = middle_of(key);
            (middle.x - origin.0).abs() <= reach && (middle.z - origin.1).abs() <= reach
        });
        let shared: Arc<[OpenTunnel]> = open.into();
        for &key in &wanted {
            self.send_for(key, ticket, shared.clone());
        }
        Coming { open: open.to_vec(), ticket, tiles: BTreeMap::new(), most: wanted.len(), waited: 0 }
    }

    /// Tiles that hold any part of a tunnel that is open either now or in `open`, but not in both.
    fn around(&self, open: &[OpenTunnel]) -> BTreeSet<Key> {
        let lacks = |list: &[OpenTunnel], t: &OpenTunnel| !list.iter().any(|u| u.road == t.road && u.from == t.from);
        let changed = open.iter().filter(|t| lacks(&self.open, t)).chain(self.open.iter().filter(|t| lacks(open, t)));
        let mut tiles = BTreeSet::new();
        for t in changed {
            let line = &self.land.roads[t.road];
            for i in t.from.saturating_sub(2)..=(t.to + 2).min(line.count - 1) {
                for (ox, oz) in [(-8.0, -8.0), (8.0, -8.0), (-8.0, 8.0), (8.0, 8.0)] {
                    tiles.insert((((line.x[i] + ox) / TILE).floor() as i32, ((line.z[i] + oz) / TILE).floor() as i32));
                }
            }
        }
        tiles
    }

    /// Lets another thread make a tile.
    fn send_for(&self, key: Key, ticket: u32, open: Arc<[OpenTunnel]>) {
        let (land, outbox) = (self.land.clone(), self.outbox.clone());
        rayon::spawn(move || {
            // Nobody listens any more once the drive is over.
            let _ = outbox.send(Delivery { ticket, key, made: Made::new(&land, key, &open) });
        });
    }

    /// Takes in what other threads have made.
    fn collect(&mut self) {
        while let Ok(Delivery { ticket, key, made }) = self.inbox.try_recv() {
            if ticket == self.ticket {
                self.asked.remove(&key);
                // It may have been made here because it could not wait.
                self.made.entry(key).or_insert(made);
                self.idle = false;
            } else if let Some(coming) = self.coming.as_mut().filter(|c| c.ticket == ticket) {
                coming.tiles.insert(key, made);
            }
        }
    }

    /// Makes at most one tile that will be needed soon, or asks for one, and gives physics at most one that is there already.
    fn prepare(&mut self, sim: &mut SimWorld, x: f64, z: f64) {
        if self.idle {
            return;
        }
        let middle = tile_of(sim.origin);
        // Solids of a tile take a while to add, so those just outside the window are added one by one before it moves there.
        let early = wider(middle).find(|key| self.made.contains_key(key) && !self.placed.iter().any(|p| p.key == *key));
        if let Some(key) = early {
            self.build(sim, key);
        }
        let mut missing = false;
        let mut best = None;
        let mut least = f64::INFINITY;
        for key in wider(middle) {
            if self.made.contains_key(&key) {
                continue;
            }
            missing = true;
            let at = middle_of(key);
            let (dx, dz) = (at.x - sim.origin.0 - x, at.z - sim.origin.1 - z);
            let d = dx * dx + dz * dz;
            if d < least && !self.asked.contains(&key) {
                (least, best) = (d, Some(key));
            }
        }
        self.idle = !missing && early.is_none();
        let Some(key) = best else { return };
        match self.supply {
            Supply::Here => {
                self.made.insert(key, Made::new(&self.land, key, &self.open));
            }
            Supply::Background if self.asked.len() < ASKED => {
                self.asked.insert(key);
                self.send_for(key, self.ticket, self.open.as_slice().into());
            }
            Supply::Background => {}
        }
    }

    /// Moves the window. Gives how far everything in it moves the other way.
    fn shift(&mut self, sim: &mut SimWorld, dx: f64, dz: f64) -> (f64, f64) {
        sim.origin.0 += dx;
        sim.origin.1 += dz;
        self.moves += 1;
        self.renew(sim);
        (-dx, -dz)
    }

    /// Makes what is missing, and fills the map and the physics world with the tiles of the window.
    fn renew(&mut self, sim: &mut SimWorld) {
        self.idle = false;
        let middle = tile_of(sim.origin);
        let missing: Vec<Key> = window(middle).filter(|key| !self.made.contains_key(key)).collect();
        let (land, open) = (&*self.land, &*self.open);
        // One alone is made quicker here than by a pool that may be busy with something else.
        if let [key] = missing[..] {
            let made = Made::new(land, key, open);
            self.made.insert(key, made);
        } else if !missing.is_empty() {
            let made: Vec<_> = missing.par_iter().map(|&key| (key, Made::new(land, key, open))).collect();
            self.made.extend(made);
        }
        self.gather(&mut sim.map, middle);
        self.made.retain(|&(tx, tz), _| (tx - middle.0).abs() <= ACROSS && (tz - middle.1).abs() <= ACROSS);
        self.place(sim, middle);
    }

    /// Copies the tiles of the window into the arrays that everything else reads.
    fn gather(&self, map: &mut GameMap, middle: Key) {
        let GroundLookup::Window { surfaces, water } = &mut map.ground else { return };
        for (n, key) in window(middle).enumerate() {
            let (a, b) = (n % ACROSS as usize * SIDE, n / ACROSS as usize * SIDE);
            let made = &self.made[&key];
            for (j, row) in made.tile.heights.chunks_exact(SIDE + 1).enumerate() {
                let to = (b + j) * STRIDE + a;
                map.heights[to..=to + SIDE].copy_from_slice(row);
            }
            for (j, (row, wet)) in made.tile.surfaces.chunks_exact(SIDE).zip(made.water.chunks_exact(SIDE)).enumerate() {
                let to = (b + j) * CELLS + a;
                surfaces[to..to + SIDE].copy_from_slice(row);
                water[to..to + SIDE].copy_from_slice(wet);
            }
        }
    }

    /// Gives the physics world the ground and solids of the window, and takes away what has been left behind.
    fn place(&mut self, sim: &mut SimWorld, middle: Key) {
        let (made, news) = (&self.made, &mut self.news);
        self.placed.retain(|placed| {
            let (dx, dz) = (placed.key.0 - middle.0, placed.key.1 - middle.1);
            let inside = (-HALF - 1..=HALF).contains(&dx) && (-HALF - 1..=HALF).contains(&dz);
            if inside && made.get(&placed.key).is_some_and(|m| Arc::ptr_eq(&m.tile, &placed.tile)) {
                return true;
            }
            for &(collider, _) in &placed.colliders {
                sim.remove_solid(collider);
            }
            tell(news, &placed.tile, false);
            false
        });
        for placed in &self.placed {
            move_to(sim, placed);
        }
        for key in window(middle) {
            if !self.placed.iter().any(|p| p.key == key) {
                self.build(sim, key);
            }
        }
        let made = &self.made;
        sim.ground.mark(window(middle).flat_map(|key| &made[&key].tile.things.boxes), -sim.origin.0, -sim.origin.1);
    }

    /// Adds the ground and solids of one tile that has been made.
    fn build(&mut self, sim: &mut SimWorld, key: Key) {
        let Made { tile, ground, obstacles, .. } = &self.made[&key];
        let middle = middle_of(key);
        let mut colliders = Vec::with_capacity(2 + tile.things.boxes.len());
        colliders.push((sim.physics.create_collider(ground.clone(), None), middle));
        if let Some(obstacles) = obstacles {
            colliders.push((sim.physics.create_collider(obstacles.clone(), None), middle));
        }
        colliders.extend(tile.things.boxes.iter().map(|it| (sim.add_box(it), it.position)));
        let placed = Placed { key, tile: tile.clone(), colliders };
        move_to(sim, &placed);
        tell(&mut self.news, tile, true);
        self.placed.push(placed);
    }
}

/// Puts a tile where it belongs in the window.
fn move_to(sim: &mut SimWorld, placed: &Placed) {
    let (ox, oz) = sim.origin;
    for &(collider, p) in &placed.colliders {
        sim.physics.collider_mut(collider).set_translation(to_vector(Vec3::new(p.x - ox, p.y, p.z - oz)));
    }
}

/// Notes that a tile has come or gone. One that did both while nobody listened is not worth mentioning.
fn tell(news: &mut Vec<(Arc<GroundTile>, bool)>, tile: &Arc<GroundTile>, here: bool) {
    match news.iter().position(|(other, was)| *was != here && Arc::ptr_eq(other, tile)) {
        Some(k) => drop(news.remove(k)),
        None => news.push((tile.clone(), here)),
    }
}
