//! Where birds can be: wires, roofs, treetops, fields, the edges of roads and the banks of rivers. All of it is read from
//! the same plans that the picture is made from, square by square, away from the thread that draws.
use glam::{DVec2, DVec3, Vec3};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use world::{hash2, homes_on, line_of, plants_on, sample_of, street_on, Built, Building, Cover, Land, Plant, Roof, PLANT_STRIDE, REAL_HEIGHT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HauntKind {
    Field,
    Verge,
    Shore,
    Wire,
    Roof,
    Tree,
    /// The roof of a truck that stands with its engine off.
    Truck,
}
pub const HAUNTS: usize = 7;

impl HauntKind {
    /// Whether birds walk about there.
    pub fn ground(self) -> bool {
        matches!(self, Self::Field | Self::Verge | Self::Shore)
    }
}

/// The room that a place offers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Level ground, so many metres around.
    Ground(f32),
    /// From one end to the other, sagging by so much in the middle.
    Line(DVec3, DVec3, f32),
    /// A flat roof: its middle, and half of its two sides.
    Deck(Vec3, Vec3),
    /// A tree: its height, half its width, and whether it comes to a point.
    Crown(f32, f32, bool),
}

/// Square, and number in it.
pub type HauntId = (i32, i32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haunt {
    pub id: HauntId,
    pub kind: HauntKind,
    /// Its middle. A tree is measured from its foot.
    pub at: DVec3,
    pub shape: Shape,
    /// What there is to eat, 0 to 1.
    pub food: f32,
}

impl Haunt {
    /// Where birds gather, for flying there.
    pub fn top(&self) -> DVec3 {
        match self.shape {
            Shape::Crown(tall, ..) => self.at + DVec3::Y * f64::from(tall) * 0.85,
            _ => self.at,
        }
    }

    /// One of the spots to sit on, and which way to look from there. Three numbers from 0 to 1 choose it, and birds on a
    /// line sit around `along`, because they like to sit together.
    pub fn spot(&self, along: f64, close: f64, [a, b, c]: [f64; 3]) -> (DVec3, f32) {
        let angle = a * TAU;
        match self.shape {
            Shape::Ground(reach) => {
                let far = f64::from(reach) * b.sqrt();
                (self.at + DVec3::new(angle.sin() * far, 0., angle.cos() * far), (c * TAU) as f32)
            }
            Shape::Line(from, to, sag) => {
                let long = from.distance(to).max(0.1);
                let t = (along + (a + b - 1.) * close / long).clamp(0.02, 0.98);
                // Wires are drawn as seven straight pieces.
                let at = |t: f64| from.lerp(to, t) - DVec3::Y * f64::from(sag) * 4. * t * (1. - t);
                let p = if sag > 0. {
                    let k = (t * 7.).floor();
                    at(k / 7.).lerp(at((k + 1.) / 7.), t * 7. - k)
                } else {
                    at(t)
                };
                let way = to - from;
                (p, way.z.atan2(-way.x) as f32 + if c < 0.75 { 0. } else { std::f32::consts::PI })
            }
            Shape::Deck(u, v) => (self.at + (u * (a * 2. - 1.) as f32 + v * (b * 2. - 1.) as f32).as_dvec3(), (c * TAU) as f32),
            Shape::Crown(tall, half, pointed) => {
                let (tall, half) = (f64::from(tall), f64::from(half));
                // The best seat is at the very top.
                let (up, out) = if pointed {
                    let up = 0.98 - 0.22 * b;
                    (up, half * (1. - up) * 0.9)
                } else {
                    let out = 0.75 * b.sqrt();
                    (0.68 + 0.3 * (1. - out * out).sqrt(), out * half)
                };
                (self.at + DVec3::new(angle.sin() * out, tall * up, angle.cos() * out), angle as f32)
            }
        }
    }
}

/// Metres along one side of a square, and the squares of its map of heights.
pub const CELL: f64 = 128.;
const TOPS: usize = 16;
const TOP_STEP: f64 = CELL / TOPS as f64;
/// Squares that are kept around the eye.
const REACH: i32 = 3;

pub struct Cell {
    pub haunts: Vec<Haunt>,
    /// Height of the highest thing on each small square, so that nobody flies into it.
    tops: [f32; TOPS * TOPS],
    /// Real metres above the sea.
    pub real: f32,
    /// How much of the square is woods, fields, houses and river bank, 0 to 1.
    pub forest: f32,
    pub fields: f32,
    pub settled: f32,
    pub water: f32,
}

type Key = (i32, i32);

pub struct Haunts {
    land: Arc<Land>,
    cells: HashMap<Key, Cell>,
    busy: Vec<Key>,
    outbox: Sender<(Key, Cell)>,
    inbox: Receiver<(Key, Cell)>,
}

fn key_of(x: f64, z: f64) -> Key {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

/// The squares around one, as a disc.
fn around((x, z): Key) -> impl Iterator<Item = Key> {
    (-REACH..=REACH).flat_map(move |j| (-REACH..=REACH).filter(move |i| i * i + j * j <= REACH * REACH + 1).map(move |i| (x + i, z + j)))
}

impl Haunts {
    pub fn new(land: Arc<Land>) -> Self {
        let (outbox, inbox) = channel();
        Self { land, cells: HashMap::new(), busy: vec![], outbox, inbox }
    }

    /// Keeps the squares around a place, and makes a few of the missing ones at a time. `wait` has all of them at once.
    pub fn follow(&mut self, eye: DVec3, wait: bool) {
        while let Ok((key, cell)) = self.inbox.try_recv() {
            self.busy.retain(|k| *k != key);
            self.cells.insert(key, cell);
        }
        let (x, z) = key_of(eye.x, eye.z);
        self.cells.retain(|k, _| (k.0 - x).abs() <= REACH + 1 && (k.1 - z).abs() <= REACH + 1);
        let mut wanted: Vec<Key> = around((x, z)).filter(|k| !self.cells.contains_key(k)).collect();
        if wait {
            use rayon::prelude::*;
            let land = &self.land;
            self.cells.extend(wanted.into_par_iter().map(|k| (k, survey(land, k))).collect::<Vec<_>>());
            return;
        }
        wanted.retain(|k| !self.busy.contains(k));
        wanted.sort_unstable_by_key(|k| (k.0 - x).pow(2) + (k.1 - z).pow(2));
        // In a new country all hands are needed. Later a few squares are missing at a time.
        let hands = if self.cells.len() < 12 { 5 } else { 1usize };
        for key in wanted.into_iter().take(hands.saturating_sub(self.busy.len())) {
            self.busy.push(key);
            let (land, outbox) = (self.land.clone(), self.outbox.clone());
            rayon::spawn(move || {
                let _ = outbox.send((key, survey(&land, key)));
            });
        }
    }

    /// Whether everything around a place is known.
    pub fn ready(&self, eye: DVec3) -> bool {
        around(key_of(eye.x, eye.z)).all(|k| self.cells.contains_key(&k))
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn cell_at(&self, at: DVec3) -> Option<&Cell> {
        self.cells.get(&key_of(at.x, at.z))
    }

    /// Every place that has been found, in the same order each time.
    pub fn all(&self) -> impl Iterator<Item = &Haunt> {
        let mut keys: Vec<&Key> = self.cells.keys().collect();
        keys.sort_unstable();
        keys.into_iter().flat_map(|k| &self.cells[k].haunts)
    }

    pub fn find(&self, id: HauntId) -> Option<&Haunt> {
        self.cells.get(&(id.0, id.1))?.haunts.get(id.2 as usize)
    }

    /// Height that is clear of trees, roofs and wires.
    pub fn top(&self, x: f64, z: f64) -> f64 {
        let key = key_of(x, z);
        self.cells.get(&key).map_or_else(
            || self.land.smooth_at(x, z) + 14.,
            |cell| {
                let on = |v: f64, k: i32| (((v - f64::from(k) * CELL) / TOP_STEP) as usize).min(TOPS - 1);
                f64::from(cell.tops[on(z, key.1) * TOPS + on(x, key.0)])
            },
        )
    }

    /// Height of the ground that feet stand on.
    pub fn ground(&self, x: f64, z: f64) -> f64 {
        self.land.height_at(x, z, &[])
    }

    pub fn land(&self) -> &Land {
        &self.land
    }
}

/// Finds everything on one square.
fn survey(land: &Land, key: Key) -> Cell {
    let (x0, z0) = (f64::from(key.0) * CELL, f64::from(key.1) * CELL);
    const STEP: f64 = 4.;
    let side = (CELL / STEP) as usize + 1;
    let ground = land.survey(x0, z0, STEP, side, STEP, &[]);
    let mut tops = [f32::MIN; TOPS * TOPS];
    for (k, y) in ground.height.iter().enumerate() {
        let (i, j) = ((k % side) / 2, (k / side) / 2);
        let top = &mut tops[j.min(TOPS - 1) * TOPS + i.min(TOPS - 1)];
        *top = top.max(*y);
    }
    // Raises whatever a round thing covers.
    let mut raise = |x: f64, z: f64, half: f64, y: f64| {
        let on = |v: f64| ((v / TOP_STEP).floor().max(0.) as usize).min(TOPS - 1);
        for j in on(z - z0 - half)..=on(z - z0 + half) {
            for i in on(x - x0 - half)..=on(x - x0 + half) {
                let top = &mut tops[j * TOPS + i];
                *top = top.max(y as f32);
            }
        }
    };
    let mut haunts: Vec<Haunt> = Vec::new();
    let luck = |n: usize, k: i32| hash2(key.0.wrapping_mul(7919).wrapping_add(n as i32), key.1, 1700 + k);
    let inside = |x: f64, z: f64| x >= x0 && x < x0 + CELL && z >= z0 && z < z0 + CELL;
    let put = |haunts: &mut Vec<Haunt>, kind, at, shape, food| haunts.push(Haunt { id: (key.0, key.1, haunts.len() as u32), kind, at, shape, food });

    let mut homes = Vec::new();
    homes_on(land, x0 - 16., z0 - 16., CELL + 32., &mut homes);
    for h in &homes {
        let b = Building::new(land, h);
        let Some(m) = b.masses.iter().max_by(|a, b| a.top().total_cmp(&b.top())) else { continue };
        let jut = if m.from == 0 { b.jut } else { 0. };
        let (hx, hz) = (m.wide() / 2., (m.deep() + jut) / 2.);
        let (cx, cz) = ((m.x0 + m.x1) / 2., (m.z0 + m.z1 + jut) / 2.);
        let place = |x: f64, y: f64, z: f64| {
            let (wx, wz) = b.world(x, z);
            DVec3::new(wx, h.y + y, wz)
        };
        let rise = m.rise(b.pitch);
        raise(h.x, h.z, h.wide.max(h.deep) / 2. + 1., h.y + m.top() + rise + 1.);
        let middle = place(cx, m.top(), cz);
        if !inside(middle.x, middle.z) {
            continue;
        }
        let slate = b.sheet_number >= 8 && h.style == world::HomeStyle::Timber;
        // The ridge is drawn so high above the walls.
        let high = m.top() + 0.08 + if slate { 0.17 + 0.11 } else { 0.07 + 0.065 };
        let (p, q) = if m.along { (hx, hz) } else { (hz, hx) };
        let ridge = |p: f64, q: f64, along: bool| {
            let end = |s: f64| if along { place(cx + s * p, high + q * b.pitch, cz) } else { place(cx, high + q * b.pitch, cz + s * p) };
            Shape::Line(end(1.), end(-1.), 0.)
        };
        let shape = match m.roof {
            Roof::Flat => {
                let edge = |x: f64, z: f64| (place(cx + x, 0., cz + z) - place(cx, 0., cz)).as_vec3();
                Shape::Deck(edge((hx - 0.7).max(0.3), 0.), edge(0., (hz - 0.7).max(0.3)))
            }
            Roof::Gable => ridge(p, q, m.along),
            Roof::Hip if p >= q => ridge((p - q).max(0.3), q, m.along),
            Roof::Hip => ridge((q - p).max(0.3), p, !m.along),
            Roof::Shed => continue,
        };
        let up = if m.roof == Roof::Flat { 0.13 } else { high - m.top() + p.min(q) * b.pitch };
        put(&mut haunts, HauntKind::Roof, middle + DVec3::Y * up, shape, if m.roof == Roof::Flat { 0.6 } else { 0.1 });
    }

    for p in &street_on(land, x0, z0, CELL, &[]).posts {
        raise(p.x, p.z, 1.5, p.y + p.tall + 0.5);
        let Some(n) = p.next.filter(|_| p.kind == world::PostKind::Pole) else { continue };
        for k in 0..=4 {
            let t = f64::from(k) / 4.;
            raise(p.x + (n.x - p.x) * t, p.z + (n.z - p.z) * t, 2., p.y + p.tall + (n.y + n.tall - p.y - p.tall) * t + 0.4);
        }
        let run = (n.x - p.x).hypot(n.z - p.z);
        for x in [-0.75, 0., 0.75] {
            let end = |x0: f64, y: f64, z0: f64, hx: f64, hz: f64| DVec3::new(x0 + hz * x, y - 0.148, z0 - hx * x);
            let (a, b) = (end(p.x, p.y + p.tall, p.z, p.hx, p.hz), end(n.x, n.y + n.tall, n.z, n.hx, n.hz));
            put(&mut haunts, HauntKind::Wire, a.lerp(b, 0.5), Shape::Line(a, b, (0.35 + run * 0.016 + x * 0.06) as f32), 0.);
        }
    }

    let mut plants = Vec::new();
    plants_on(land, &ground, x0, z0, CELL, &homes, &mut plants);
    let mut trees = 0;
    let mut trunks = Vec::new();
    for (n, p) in plants.chunks_exact(PLANT_STRIDE).enumerate() {
        let kind = Plant::from_f32(p[5]);
        if matches!(kind, Plant::Boulder | Plant::Shrub) {
            continue;
        }
        let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        raise(x, z, f64::from(p[4]) * 0.8, y + f64::from(p[3]) + 0.5);
        trunks.push(DVec2::new(x, z));
        trees += 1;
        if p[3] > 5. && luck(n, 0) < 0.14 {
            let pointed = matches!(kind, Plant::Pine | Plant::Cedar | Plant::Fir | Plant::Poplar | Plant::Eucalyptus);
            put(&mut haunts, HauntKind::Tree, DVec3::new(x, y, z), Shape::Crown(p[3], p[4], pointed), if pointed { 0.35 } else { 0.7 });
        }
    }

    let level = |x: f64, z: f64| {
        let at = |x: f64, z: f64| land.smooth_at(x, z);
        (at(x + 3., z) - at(x - 3., z)).hypot(at(x, z + 3.) - at(x, z - 3.)) / 6.
    };
    let open = |x: f64, z: f64, room: f64| trunks.iter().all(|t| t.distance_squared(DVec2::new(x, z)) > room * room) && homes.iter().all(|h| (h.x - x).hypot(h.z - z) > h.wide.max(h.deep) * 0.7 + room);
    let (mut fields, mut settled) = (0, 0.);
    for n in 0..64 {
        let (x, z) = (x0 + (f64::from(n % 8) + 0.15 + luck(n as usize, 1) * 0.7) * 16., z0 + (f64::from(n / 8) + 0.15 + luck(n as usize, 2) * 0.7) * 16.);
        settled += land.settled(x, z).max(0.) as f32 / 64.;
        let food = match land.cover_at(x, z) {
            Cover::Crops => 1.,
            Cover::Wetland => 0.9,
            Cover::Grass => 0.75,
            Cover::Orchard => 0.6,
            Cover::Moss | Cover::Shrub => 0.4,
            Cover::Bare => 0.25,
            _ => continue,
        };
        fields += i32::from(food > 0.5);
        if level(x, z) < 0.3 && open(x, z, 2.5) && land.road_gap(x, z, 8.) > 2.5 && land.river_gap(x, z, 8.) > 1. {
            put(&mut haunts, HauntKind::Field, DVec3::new(x, land.height_at(x, z, &[]), z), Shape::Ground(3.4), food);
        }
    }

    let mut pieces = Vec::new();
    land.road_index.within(x0, z0, x0 + CELL, z0 + CELL, &mut pieces);
    for &piece in &pieces {
        let (l, i) = (line_of(piece), sample_of(piece));
        let r = &land.roads[l];
        if i % 6 != 1 || r.built[i] != Built::Open || !inside(r.x[i], r.z[i]) {
            continue;
        }
        let way = if (i / 6 + l) % 2 == 0 { 1 } else { -1 };
        let (dx, dz) = (r.x[i + 1] - r.x[i], r.z[i + 1] - r.z[i]);
        let run = dx.hypot(dz).max(0.01);
        // Half on the tarmac, where grain falls off the lorries.
        let out = f64::from(way) * (f64::from(r.paved[i]) + 0.5);
        let (x, z) = (r.x[i] + dz / run * out, r.z[i] - dx / run * out);
        if r.fall(way)[i] < 1.2 && open(x, z, 1.5) {
            put(&mut haunts, HauntKind::Verge, DVec3::new(x, land.height_at(x, z, &[]), z), Shape::Ground(1.8), 0.9);
        }
    }

    land.river_index.within(x0, z0, x0 + CELL, z0 + CELL, &mut pieces);
    let mut water: f32 = 0.;
    for &piece in &pieces {
        let (l, i) = (line_of(piece), sample_of(piece));
        let r = &land.rivers()[l];
        if !inside(r.x[i], r.z[i]) {
            continue;
        }
        water += 0.2;
        let (dx, dz) = (r.x[i + 1] - r.x[i], r.z[i + 1] - r.z[i]);
        let run = dx.hypot(dz).max(0.01);
        for way in [1., -1.] {
            let out = way * (f64::from(r.half[i]) + 1.6);
            let (x, z) = (r.x[i] + dz / run * out, r.z[i] - dx / run * out);
            let y = land.height_at(x, z, &[]);
            if y > r.level[i] + 0.04 && y < r.level[i] + 2. && open(x, z, 1.5) && land.road_gap(x, z, 6.) > 2. {
                put(&mut haunts, HauntKind::Shore, DVec3::new(x, y, z), Shape::Ground(1.5), 0.8);
            }
        }
    }
    let middle = land.smooth_at(x0 + CELL / 2., z0 + CELL / 2.);
    Cell { haunts, tops, real: (middle * REAL_HEIGHT) as f32, forest: (trees as f32 / 110.).min(1.), fields: fields as f32 / 64., settled: settled.min(1.), water: water.min(1.) }
}
