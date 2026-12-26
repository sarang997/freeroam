//! Flocks, cattle, pack animals, monkeys and people on foot.
use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::Arc;

use rapier3d::prelude::{ColliderBuilder, RigidBodyBuilder, RigidBodyHandle};
use world::{dryness_at, hash2, js_round, js_sign, line_of, sample_of, Built, Cover, GameMap, Land, Quat, RoadKind, RoadLine, RoadNet, Vec3, REAL_HEIGHT, ROAD_STEP};

use super::crossings::Way;
use super::happenings::{HappeningKind, Happenings};
use super::road_traffic::{Being, RoadTraffic};
use crate::clock::STEP_SECONDS;
use crate::ground::{group, groups};
use crate::math::clamp;
use crate::physics::{to_rotation, to_vector};
use crate::world::SimWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CreatureName {
    Sheep,
    Goat,
    CowWalk,
    Yak,
    Mule,
    Dog,
    Monkey,
    MonkeySit,
    Man,
    Woman,
    WomanLoad,
    Shepherd,
    Child,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupName {
    Flock,
    Cattle,
    Yaks,
    Mules,
    Monkeys,
    Dogs,
    People,
    School,
}

/// Metres from its middle to its nose and to its side, walking and running speed, and whether a truck cannot push past it.
#[derive(Clone, Copy, Debug)]
pub struct Build {
    pub long: f64,
    pub wide: f64,
    pub walk: f64,
    pub run: f64,
    pub solid: bool,
    pub tall: f64,
}
const fn of(long: f64, wide: f64, walk: f64, run: f64, solid: bool, tall: f64) -> Build {
    Build { long, wide, walk, run, solid, tall }
}
/// In the order of `CreatureName`.
const BUILDS: [Build; 13] = [
    of(0.5, 0.24, 0.95, 4.6, false, 0.8),
    of(0.55, 0.2, 1.05, 5.0, false, 1.0),
    of(1.15, 0.34, 0.8, 3.4, true, 1.4),
    of(1.2, 0.44, 0.75, 3.4, true, 1.5),
    of(1.0, 0.56, 1.15, 3.6, true, 1.6),
    of(0.42, 0.14, 1.3, 6.0, false, 0.7),
    of(0.38, 0.15, 1.1, 5.5, false, 0.6),
    of(0.25, 0.17, 0.0, 5.5, false, 0.6),
    of(0.25, 0.28, 1.3, 4.4, false, 1.7),
    of(0.25, 0.27, 1.15, 4.0, false, 1.6),
    of(0.42, 0.32, 0.95, 3.6, false, 1.6),
    of(0.3, 0.32, 1.05, 4.2, false, 1.7),
    of(0.2, 0.2, 1.2, 4.6, false, 1.2),
];

impl CreatureName {
    pub const fn build(self) -> &'static Build {
        &BUILDS[self as usize]
    }

    const fn voice(self) -> Option<HappeningKind> {
        match self {
            Self::Sheep => Some(HappeningKind::Sheep),
            Self::Goat => Some(HappeningKind::Goat),
            Self::CowWalk => Some(HappeningKind::Cow),
            Self::Yak => Some(HappeningKind::Yak),
            Self::Mule => Some(HappeningKind::Mule),
            Self::Dog => Some(HappeningKind::Dog),
            Self::Monkey | Self::MonkeySit => Some(HappeningKind::Monkey),
            Self::Shepherd => Some(HappeningKind::Whistle),
            Self::Man | Self::Woman | Self::WomanLoad | Self::Child => None,
        }
    }
}

const POOL: usize = 60;
/// The most that one group can count: a shepherd, his dog and 26 animals.
const MOST: usize = 28;
/// The most groups that others have to allow for at once, on either side of the road.
const NOTED: usize = 48;
/// Metres of road that share one chance of meeting somebody.
const SLOT: f64 = 96.0;
/// Metres at which groups come into being and are forgotten.
const NEAR: f64 = 175.0;
const FAR: f64 = 300.0;
const GONE: f64 = 345.0;
/// Metres around the truck that stay empty when a drive starts.
const FRONT: f64 = 45.0;
/// Room around the truck that nobody is ever found in.
const HALF_WIDE: f64 = 1.02;
const HALF_LONG: f64 = 2.2;
/// Seconds before the truck arrives at which they start to run.
const NOTICE: f64 = 1.9;
const SOLIDS: usize = 10;

#[inline]
fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

/// The sample of a road that is nearest to a place along it.
#[inline]
fn sample_at(line: &RoadLine, s: f64) -> usize {
    clamp(js_round(s / ROAD_STEP), 0.0, (line.count - 1) as f64) as usize
}

/// One animal or person. Positions are those of the physics window, before and after the last tick.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub here: bool,
    pub kind: CreatureName,
    /// Which of its kind it is, for its colours and size.
    pub look: f64,
    pub size: f64,
    pub s: f64,
    pub aside: f64,
    /// Along the road toward higher samples, and to the left of it, in m/s.
    pub vs: f64,
    pub va: f64,
    /// Its own place in the group.
    pub ds: f64,
    pub da: f64,
    /// Seconds for which it runs.
    pub fright: f64,
    /// How far its head is down, from 0 to 1.
    pub graze: f64,
    /// Distance walked, for its steps, and how fast that grows.
    pub gone: f64,
    pub pace: f64,
    pub yaw: f64,
    pub turned: f64,
    /// How steeply the ground rises the way it faces.
    pub slope: f64,
    /// Which way the road runs here, and how its neighbours push it along and across.
    pub hx: f64,
    pub hz: f64,
    pub ps: f64,
    pub pa: f64,
    pub at: Vec3,
    pub was: Vec3,
    /// Goes up whenever it is put somewhere else.
    pub jumps: u32,
}

impl Walker {
    const fn new() -> Self {
        let away = Vec3::new(0.0, -900.0, 0.0);
        Self {
            here: false,
            kind: CreatureName::Sheep,
            look: 0.0,
            size: 1.0,
            s: 0.0,
            aside: 0.0,
            vs: 0.0,
            va: 0.0,
            ds: 0.0,
            da: 0.0,
            fright: 0.0,
            graze: 0.0,
            gone: 0.0,
            pace: 0.0,
            yaw: 0.0,
            turned: 0.0,
            slope: 0.0,
            hx: 0.0,
            hz: 1.0,
            ps: 0.0,
            pa: 0.0,
            at: away,
            was: away,
            jumps: 0,
        }
    }

    /// Whether this one takes its turn in a tick in which every `n`th does.
    #[inline]
    fn turn(&self, tick: i32, n: i32) -> bool {
        (tick + (self.look * 997.0) as i32) % n == 0
    }
}

/// Animals and people that belong together.
#[derive(Clone, Debug)]
pub struct Company {
    pub name: GroupName,
    pub key: i32,
    pub road: usize,
    pub way: Way,
    /// Places in `Wayfarers::walkers`.
    pub members: Vec<usize>,
    /// Vehicles that are close, as places in `RoadTraffic::vehicles`.
    pub passing: Vec<usize>,
    pub seed: i32,
    /// The middle of the group.
    pub s: f64,
    pub aside: f64,
    /// Where across the road it wants to be, and how far its members stray from there.
    pub home: f64,
    pub spread: f64,
    /// Seconds left of walking or standing.
    pub mood: f64,
    pub walking: bool,
    /// Seconds for which it keeps to the side of the road.
    pub yields: f64,
    /// Which side that is: 1 on the left and -1 on the right.
    pub side: i32,
    /// Seconds for which somebody has waited for it.
    pub held: f64,
    pub voice: f64,
    pub turns: i32,
}

/// The truck on its road, as those on foot see it.
#[derive(Clone, Copy, Debug)]
struct Here {
    x: f64,
    y: f64,
    z: f64,
    /// Its speed along the axes of the window, and which way it points.
    vx: f64,
    vz: f64,
    fx: f64,
    fz: f64,
    speed: f64,
}

/// A body for one of the heavy ones.
struct Solid {
    body: RigidBodyHandle,
    walker: Option<usize>,
}

/// What everyone needs to know in a tick.
struct Moment<'a> {
    land: &'a Land,
    map: &'a GameMap,
    origin: (f64, f64),
    truck: Here,
    tick: i32,
    flow: &'a RoadTraffic,
}

/// Flocks, cattle, pack animals, monkeys and people on foot, wherever the player has got to.
pub struct Wayfarers {
    pub walkers: Vec<Walker>,
    pub companies: Vec<Company>,
    /// Groups that have gone. New ones take over their lists, so that nothing has to be allocated on the way.
    spare: Vec<Company>,
    land: Arc<Land>,
    seed: i32,
    bodies: Vec<Solid>,
    met: HashSet<i32>,
    pieces: Vec<u32>,
    honks: Vec<Option<u32>>,
    tick: i32,
    truck: Here,
}

impl Wayfarers {
    pub fn new(land: Arc<Land>, flow: &RoadTraffic, sim: &mut SimWorld, seed: i32) -> Self {
        let bodies = (0..SOLIDS)
            .map(|i| {
                let body = sim.physics.create_rigid_body(RigidBodyBuilder::kinematic_position_based().translation(to_vector(Vec3::new(0.0, -900.0 - i as f64 * 4.0, 0.0))).enabled(false));
                let shape = ColliderBuilder::round_cuboid(0.24, 0.42, 0.85, 0.1).translation(to_vector(Vec3::new(0.0, 0.92, 0.0))).friction(0.3);
                sim.physics.create_collider(shape.collision_groups(groups(group::TRAFFIC, group::TRUCK | group::BARREL)), Some(body));
                Solid { body, walker: None }
            })
            .collect();
        Self {
            walkers: vec![Walker::new(); POOL],
            companies: Vec::with_capacity(POOL),
            spare: Vec::with_capacity(POOL),
            land,
            seed,
            bodies,
            met: HashSet::with_capacity(1024),
            pieces: Vec::with_capacity(1024),
            honks: vec![None; flow.vehicles.len()],
            tick: 0,
            truck: Here { x: 0.0, y: 0.0, z: 0.0, vx: 0.0, vz: 0.0, fx: 0.0, fz: 1.0, speed: 0.0 },
        }
    }

    /// Puts everyone where they would be around a place, at an hour of the day.
    pub fn settle(&mut self, sim: &SimWorld, x: f64, z: f64, hour: f64) {
        while !self.companies.is_empty() {
            self.dismiss(0);
        }
        self.met.clear();
        self.gather(sim, x, z, hour, FRONT, FAR);
    }

    /// Moves everything along with a world that has been given a new middle.
    pub fn rebase(&mut self, sim: &mut SimWorld, dx: f64, dz: f64) {
        for w in &mut self.walkers {
            for p in [&mut w.at, &mut w.was] {
                p.x += dx;
                p.z += dz;
            }
        }
        for solid in &self.bodies {
            if let Some(k) = solid.walker {
                sim.physics.body_mut(solid.body).set_translation(to_vector(self.walkers[k].at), false);
            }
        }
    }

    /// Someone at a place in the world sounds a horn.
    pub fn hear(&mut self, origin: (f64, f64), x: f64, z: f64, hx: f64, hz: f64, happenings: &mut Happenings) {
        for c in &mut self.companies {
            let close = c.members.iter().any(|&m| {
                let at = self.walkers[m].at;
                let (dx, dz) = (at.x + origin.0 - x, at.z + origin.1 - z);
                let ahead = dx * hx + dz * hz;
                ahead > -3.0 && ahead < 40.0 && (dx * hz - dz * hx).abs() < 12.0
            });
            if close {
                give_way(c, &self.walkers, 9.0 + hash2(c.seed, self.tick, 971) * 4.0, happenings);
            }
        }
    }

    /// Puts a group on the road at once, for tests and pictures. Gives its place in `companies`.
    pub fn place(&mut self, sim: &SimWorld, name: GroupName, road: usize, s: f64, way: Way, aside: Option<f64>) -> Option<usize> {
        let key = -1 - self.tick - self.companies.len() as i32;
        let k = self.form(sim, name, key, road, s, way, js_round(s) as i32 + road as i32 * 7919)?;
        let c = &mut self.companies[k];
        for &m in &c.members {
            let w = &mut self.walkers[m];
            if let Some(aside) = aside {
                w.aside = aside + w.da;
            }
            stand(&self.land, &sim.map, sim.origin, w, road, true);
        }
        if let Some(aside) = aside {
            c.home = aside;
            c.aside = aside;
        }
        Some(k)
    }

    /// One tick for everyone. Call it when the window has moved, before physics does.
    pub fn step(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, happenings: &mut Happenings, hour: f64, horn: bool) {
        self.tick = self.tick.wrapping_add(1);
        let origin = sim.origin;
        if let Some(truck) = sim.trucks.first() {
            let (p, v, q) = (truck.position(&sim.physics), truck.linvel(&sim.physics), truck.rotation(&sim.physics));
            let (fx, fz) = (2.0 * (q.x * q.z + q.w * q.y), 1.0 - 2.0 * (q.x * q.x + q.y * q.y));
            let l = hypot(fx, fz);
            let l = if l == 0.0 { 1.0 } else { l };
            self.truck = Here { x: p.x, y: p.y, z: p.z, vx: v.x, vz: v.z, fx: fx / l, fz: fz / l, speed: hypot(v.x, v.z) };
        }
        let t = self.truck;
        let (wx, wz) = (t.x + origin.0, t.z + origin.1);
        if self.tick % 20 == 0 {
            self.gather(sim, wx, wz, hour, NEAR, FAR);
        }
        if horn && self.tick % 15 == 0 {
            self.hear(origin, wx, wz, t.fx, t.fz, happenings);
        }
        if self.tick % 10 == 0 {
            self.listen(flow, happenings);
        }
        for i in (0..self.companies.len()).rev() {
            let c = &self.companies[i];
            if self.tick % 20 == 0 {
                let middle = RoadNet::new(&self.land).spot(c.road, c.s, 0.0);
                if hypot(middle.x - wx, middle.z - wz) > GONE {
                    self.dismiss(i);
                    continue;
                }
            }
            lead(&mut self.companies[i], &self.walkers, &self.land, self.tick, happenings);
        }
        let moment = Moment { land: &self.land, map: &sim.map, origin, truck: t, tick: self.tick, flow };
        for c in &self.companies {
            for &m in &c.members {
                self.walkers[m] = walk(self.walkers[m], m, c, &self.walkers, &moment, happenings);
            }
        }
        self.embody(sim);
        self.report(origin, &mut flow.walkers);
    }

    // --- Who is where -----------------------------------------------------------------------------------------------

    /// Looks at the roads between two distances, and brings in whoever chance has put there for this hour.
    fn gather(&mut self, sim: &SimWorld, x: f64, z: f64, hour: f64, least: f64, most: f64) {
        let land = self.land.clone();
        let mut pieces = std::mem::take(&mut self.pieces);
        land.road_index.within(x - most, z - most, x + most, z + most, &mut pieces);
        let mut last = -1;
        for &piece in &pieces {
            let (road, i) = (line_of(piece), sample_of(piece));
            let slot = ((i as f64 * ROAD_STEP) / SLOT).floor();
            let key = road as i32 * 16384 + slot as i32;
            if key == last || self.met.contains(&key) {
                continue;
            }
            last = key;
            let line = &land.roads[road];
            let s = (slot + 0.2 + hash2(key, 1, self.seed + 961) * 0.6) * SLOT;
            let k = js_round(s / ROAD_STEP) as usize;
            if k < 8 || k + 9 > line.count {
                continue;
            }
            let d = hypot(line.x[k] - x, line.z[k] - z);
            if d < least || d > most {
                continue;
            }
            self.met.insert(key);
            if let Some(name) = fate(&land, key, line, k, hour, self.seed) {
                let way = if hash2(key, 2, self.seed + 961) < 0.5 { 1 } else { -1 };
                self.form(sim, name, key, road, s, way, key + hour.floor() as i32 * 131);
            }
        }
        self.pieces = pieces;
        if self.met.len() > 400 {
            self.met.retain(|&key| {
                let line = &land.roads[(key / 16384) as usize];
                let k = (js_round((f64::from(key % 16384) + 0.5) * SLOT / ROAD_STEP) as usize).min(line.count - 1);
                hypot(line.x[k] - x, line.z[k] - z) <= most * 2.5
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn form(&mut self, sim: &SimWorld, name: GroupName, key: i32, road: usize, s: f64, way: Way, seed: i32) -> Option<usize> {
        let r = |k: i32| hash2(seed, k, self.seed + 963);
        let span = |k: i32, a: f64, b: f64| (a + (r(k) * (b - a + 0.999)).floor()) as i32;
        let mut who = [CreatureName::Sheep; MOST];
        let mut count = 0;
        let mut join = |kind: CreatureName| {
            who[count] = kind;
            count += 1;
        };
        match name {
            GroupName::Flock => {
                join(CreatureName::Shepherd);
                join(CreatureName::Dog);
                let goats = 0.2 + r(3) * 0.35;
                (0..span(1, 12.0, 26.0)).for_each(|i| join(if r(20 + i) < goats { CreatureName::Goat } else { CreatureName::Sheep }));
            }
            GroupName::Cattle => (0..span(1, 1.0, 4.0)).for_each(|_| join(CreatureName::CowWalk)),
            GroupName::Yaks => (0..span(1, 3.0, 6.0)).for_each(|_| join(CreatureName::Yak)),
            GroupName::Mules => {
                join(CreatureName::Man);
                (0..span(1, 3.0, 6.0)).for_each(|_| join(CreatureName::Mule));
            }
            GroupName::Monkeys => (0..span(1, 3.0, 7.0)).for_each(|i| join(if r(20 + i) < 0.55 { CreatureName::MonkeySit } else { CreatureName::Monkey })),
            GroupName::Dogs => (0..span(1, 1.0, 2.0)).for_each(|_| join(CreatureName::Dog)),
            GroupName::School => (0..span(1, 2.0, 5.0)).for_each(|_| join(CreatureName::Child)),
            GroupName::People => (0..span(1, 1.0, 3.0)).for_each(|i| {
                join(match r(20 + i) {
                    v if v < 0.4 => CreatureName::Man,
                    v if v < 0.7 => CreatureName::Woman,
                    _ => CreatureName::WomanLoad,
                });
            }),
        }
        let who = &who[..count];
        if self.walkers.iter().filter(|w| !w.here).count() < count {
            return None;
        }

        let line = &self.land.roads[road];
        let k = sample_at(line, s);
        let (paved, level) = (f64::from(line.paved[k]), f64::from(line.level[k]));
        let kind = line.kind[k];
        let (mut members, mut passing) = self.spare.pop().map_or_else(|| (Vec::with_capacity(MOST), Vec::with_capacity(16)), |c| (c.members, c.passing));
        members.clear();
        passing.clear();
        let side = if r(4) < 0.5 { 1 } else { -1 };
        let on = f64::from(side);
        let home = match name {
            // They fill the road, a little more on one side.
            GroupName::Flock => on * paved * 0.22,
            GroupName::Mules => on * paved * 0.66,
            GroupName::Cattle if kind > RoadKind::FourLane && r(5) < 0.6 => on * paved * 0.5,
            GroupName::Yaks => on * paved * 0.6,
            _ => on * ((paved + level) / 2.0 + 0.1),
        };
        let spread = match name {
            GroupName::Flock => paved * 0.72,
            GroupName::Cattle | GroupName::Yaks => 1.3,
            GroupName::Monkeys => 1.0,
            _ => 0.35,
        };
        let walking = name != GroupName::Monkeys && r(7) < 0.75;
        let w1 = f64::from(way);
        let flock = who.iter().filter(|w| matches!(w, CreatureName::Sheep | CreatureName::Goat)).count() as f64;
        let middle = (count as f64 - 1.0) / 2.0;
        let mut free = 0;
        for (n, &kind) in who.iter().enumerate() {
            while self.walkers[free].here {
                free += 1;
            }
            let i = n as f64;
            let odd = n % 2 == 1;
            let (a, b) = (r(100 + n as i32), r(140 + n as i32));
            let (ds, da) = match name {
                // The shepherd walks behind them, and the dog wherever it is needed.
                GroupName::Flock if n == 0 => (-w1 * (flock * 0.3 + 2.6), on * -0.6),
                GroupName::Flock if n == 1 => (w1 * flock * 0.12, on * (spread + 0.7)),
                GroupName::Flock => (((i - 2.0 + a * 0.9) / flock - 0.5) * flock * 0.6, (b * 2.0 - 1.0) * spread),
                GroupName::Mules if n == 0 => (w1 * 2.4, 0.5),
                GroupName::Mules => (-w1 * (i - 1.0) * 3.1, (a - 0.5) * 0.3),
                GroupName::Cattle | GroupName::Yaks => ((i - middle) * 3.0 + (a - 0.5) * 1.4, (b * 2.0 - 1.0) * spread),
                GroupName::Monkeys => ((i - middle) * 1.5 + (a - 0.5), (b * 2.0 - 1.0) * spread),
                _ => ((i - middle) * if odd { 0.7 } else { 1.1 }, if odd { 0.45 } else { -0.35 }),
            };
            let anyhow = matches!(name, GroupName::Monkeys | GroupName::Cattle | GroupName::Yaks);
            let w = &mut self.walkers[free];
            *w = Walker {
                here: true,
                kind,
                look: a * 0.61 + b * 0.39,
                size: match kind {
                    CreatureName::Child => 0.9 + a * 0.25,
                    CreatureName::Sheep | CreatureName::Goat => 0.82 + a * 0.3,
                    _ => 0.92 + a * 0.14,
                },
                ds,
                da,
                s: s + ds,
                aside: home + da,
                vs: 0.0,
                va: 0.0,
                fright: 0.0,
                graze: 0.0,
                gone: b * 5.0,
                turned: if anyhow {
                    a * 6.28 - 3.14
                } else if way == 1 {
                    0.0
                } else {
                    PI
                },
                jumps: w.jumps + 1,
                ..*w
            };
            stand(&self.land, &sim.map, sim.origin, w, road, true);
            members.push(free);
        }
        let mood = 4.0 + r(6) * 14.0;
        self.companies.push(Company { name, key, road, way, members, passing, seed, s, aside: home, home, spread, mood, walking, yields: 0.0, side, held: 0.0, voice: 2.0, turns: 0 });
        Some(self.companies.len() - 1)
    }

    fn dismiss(&mut self, k: usize) {
        let c = self.companies.remove(k);
        for &m in &c.members {
            let w = &mut self.walkers[m];
            w.here = false;
            w.at.y = -900.0;
            w.was.y = -900.0;
            w.jumps += 1;
        }
        self.spare.push(c);
    }

    // --- What they do -----------------------------------------------------------------------------------------------

    /// Drivers who sound their horns, and those who have waited long enough.
    fn listen(&mut self, flow: &RoadTraffic, happenings: &mut Happenings) {
        for c in &mut self.companies {
            let mut waits = false;
            c.passing.clear();
            for (k, v) in flow.vehicles.iter().enumerate() {
                if !v.here || v.road != c.road || v.curve().is_some() {
                    continue;
                }
                let ahead = (c.s - v.along) * v.way();
                if ahead.abs() < 46.0 {
                    c.passing.push(k);
                }
                // Nobody walks back onto the road while something is still going by.
                if c.yields > 0.0 && ahead.abs() < 20.0 && !v.broken {
                    c.yields = c.yields.max(1.6);
                }
                if !(-4.0..=34.0).contains(&ahead) {
                    continue;
                }
                if v.speed() < 1.2 && !v.broken && v.halt.is_none() {
                    waits = true;
                }
                if self.honks[k].is_some_and(|heard| heard != v.honks) {
                    give_way(c, &self.walkers, 10.0, happenings);
                }
            }
            c.held = if waits { c.held + 1.0 / 6.0 } else { (c.held - 1.0 / 12.0).max(0.0) };
            if c.held > 7.0 {
                give_way(c, &self.walkers, 12.0, happenings);
            }
        }
        for (heard, v) in self.honks.iter_mut().zip(&flow.vehicles) {
            *heard = Some(v.honks);
        }
    }

    // --- Being in the way -------------------------------------------------------------------------------------------

    /// Gives bodies to the heavy ones that are nearest to the truck.
    fn embody(&mut self, sim: &mut SimWorld) {
        let t = self.truck;
        let far = |w: &Walker| hypot(w.at.x - t.x, w.at.z - t.z);
        for solid in &mut self.bodies {
            let Some(k) = solid.walker else { continue };
            let w = &self.walkers[k];
            if !w.here || !w.kind.build().solid || far(w) > 44.0 {
                solid.walker = None;
                sim.physics.body_mut(solid.body).set_enabled(false);
            }
        }
        for (k, w) in self.walkers.iter().enumerate() {
            if !w.here || !w.kind.build().solid || far(w) > 38.0 {
                continue;
            }
            let turn = to_rotation(Quat::new(0.0, (w.yaw / 2.0).sin(), 0.0, (w.yaw / 2.0).cos()));
            if let Some(solid) = self.bodies.iter().find(|o| o.walker == Some(k)) {
                let body = sim.physics.body_mut(solid.body);
                body.set_next_kinematic_translation(to_vector(w.at));
                body.set_next_kinematic_rotation(turn);
                continue;
            }
            let Some(solid) = self.bodies.iter_mut().find(|o| o.walker.is_none()) else { return };
            solid.walker = Some(k);
            let body = sim.physics.body_mut(solid.body);
            body.set_translation(to_vector(w.at), false);
            body.set_rotation(turn, false);
            body.set_enabled(true);
        }
    }

    /// Tells drivers who is in their way. Those who stand close together count as one.
    fn report(&self, origin: (f64, f64), out: &mut Vec<Being>) {
        out.clear();
        for c in &self.companies {
            let line = &self.land.roads[c.road];
            let paved = f64::from(line.paved[sample_at(line, c.s)]);
            for left in [true, false] {
                let mut bunch = Bunch::NONE;
                for &m in &c.members {
                    let w = &self.walkers[m];
                    if (w.aside >= 0.0) != left || w.aside.abs() > paved + 0.15 {
                        continue;
                    }
                    let build = w.kind.build();
                    // Far from the others it counts for itself.
                    if bunch.n > 0.0 && (w.s - build.long > bunch.b + 7.0 || w.s + build.long < bunch.a - 7.0) {
                        bunch.put(c.road, out);
                        bunch = Bunch::NONE;
                    }
                    bunch.add(w, build, origin);
                }
                bunch.put(c.road, out);
            }
        }
    }
}

/// Some of a group who stand close together: how many, from where to where, and sums for the middle and the speed.
struct Bunch {
    n: f64,
    a: f64,
    b: f64,
    near: f64,
    wide: f64,
    at: Vec3,
    v: f64,
}

impl Bunch {
    const NONE: Self = Self { n: 0.0, a: f64::INFINITY, b: f64::NEG_INFINITY, near: f64::INFINITY, wide: f64::NEG_INFINITY, at: Vec3::ZERO, v: 0.0 };

    fn add(&mut self, w: &Walker, build: &Build, origin: (f64, f64)) {
        self.n += 1.0;
        self.a = self.a.min(w.s - build.long);
        self.b = self.b.max(w.s + build.long);
        self.near = self.near.min(w.aside - build.wide);
        self.wide = self.wide.max(w.aside + build.wide);
        self.at.x += w.at.x + origin.0;
        self.at.y += w.at.y;
        self.at.z += w.at.z + origin.1;
        self.v += w.vs;
    }

    fn put(&self, road: usize, out: &mut Vec<Being>) {
        let Self { n, a, b, near, wide, at, v } = *self;
        if n == 0.0 || out.len() == NOTED {
            return;
        }
        out.push(Being {
            road: road as i32,
            s: (a + b) / 2.0,
            aside: (near + wide) / 2.0,
            speed: v / n,
            half_length: (b - a) / 2.0,
            half_width: (wide - near) / 2.0,
            x: at.x / n,
            y: at.y / n,
            z: at.z / n,
            ..Being::new(None)
        });
    }
}

/// Who is on a stretch of road at an hour of the day, if anyone.
fn fate(land: &Land, key: i32, line: &RoadLine, k: usize, hour: f64, seed: i32) -> Option<GroupName> {
    if line.built[k.saturating_sub(8)..=(k + 8).min(line.count - 1)].iter().any(|&b| b != Built::Open) {
        return None;
    }
    let (x, z, kind) = (line.x[k], line.z[k], line.kind[k]);
    let real = line.y[k] * REAL_HEIGHT;
    let town = land.settled(x, z);
    let dry = dryness_at(x, z);
    let cover = land.cover_at(x + 14.0, z + 14.0);
    let day = hour > 6.0 && hour < 19.0;
    let rare = if day { 1.0 } else { 0.12 };
    let school = (hour > 7.2 && hour < 8.9) || (hour > 13.5 && hour < 15.0);
    let mut r = hash2(key, hour.floor() as i32, seed + 962);
    let mut chance = |p: f64| {
        r -= p;
        r < 0.0
    };
    if kind <= RoadKind::FourLane {
        // Nobody walks in the lanes of a highway, but there are people beside it wherever it runs through a town.
        if chance(0.012 * rare) {
            return Some(GroupName::Cattle);
        }
        if town <= 0.0 {
            return None;
        }
        return if chance(0.16 * rare) {
            Some(GroupName::People)
        } else if chance(0.05) {
            Some(GroupName::Dogs)
        } else {
            None
        };
    }
    if kind >= RoadKind::Hill && real > 700.0 && real < 4300.0 && town < 0.35 && chance(0.055 * if day { 1.0 } else { 0.05 }) {
        return Some(GroupName::Flock);
    }
    if kind == RoadKind::Highway && real > 900.0 && real < 2200.0 && town < 0.0 && chance(0.012 * rare) {
        return Some(GroupName::Flock);
    }
    if dry > 0.5 && real > 3000.0 && town < 0.4 && chance(0.05 * rare) {
        return Some(GroupName::Yaks);
    }
    if town > -0.9 && real < 2200.0 && chance(if town > 0.0 { 0.065 } else { 0.045 } * rare) {
        return Some(GroupName::Cattle);
    }
    if kind >= RoadKind::Hill && real > 1200.0 && real < 4200.0 && town < 0.2 && chance(0.022 * rare) {
        return Some(GroupName::Mules);
    }
    if matches!(cover, Cover::Trees | Cover::Shrub) && real > 500.0 && real < 2700.0 && town < 0.1 && chance(if day { 0.06 } else { 0.0 }) {
        return Some(GroupName::Monkeys);
    }
    if town > -0.6 && chance(if town > 0.0 { 0.09 } else { 0.03 }) {
        return Some(GroupName::Dogs);
    }
    if school && town > -0.8 && chance(0.13) {
        return Some(GroupName::School);
    }
    if town > -1.0 && chance(if town > 0.0 { 0.4 } else { 0.16 } * rare) {
        return Some(GroupName::People);
    }
    None
}

fn say(kind: Option<HappeningKind>, w: &Walker, strength: f64, happenings: &mut Happenings) {
    if let Some(kind) = kind {
        happenings.add(kind, w.at.x, w.at.y + 0.8, w.at.z, strength);
    }
}

fn give_way(c: &mut Company, walkers: &[Walker], seconds: f64, happenings: &mut Happenings) {
    if c.yields <= 0.0 {
        // To the side that most of them are on already.
        c.side = if c.members.iter().fold(0.0, |sum, &m| sum + walkers[m].aside) >= 0.0 { 1 } else { -1 };
        let flock = c.name == GroupName::Flock;
        let first = &walkers[c.members[if flock { 2 } else { 0 }]];
        if flock {
            say(Some(HappeningKind::Whistle), &walkers[c.members[0]], 0.8, happenings);
        }
        say(first.kind.voice(), first, 0.7, happenings);
        if c.members.len() > 2 {
            say(Some(HappeningKind::Hooves), &walkers[c.members[2]], 0.5, happenings);
        }
    }
    c.yields = c.yields.max(seconds);
}

/// Moves the middle of a group, and decides what it does next.
fn lead(c: &mut Company, walkers: &[Walker], land: &Land, tick: i32, happenings: &mut Happenings) {
    let line = &land.roads[c.road];
    let k = sample_at(line, c.s);
    let (paved, level) = (f64::from(line.paved[k]), f64::from(line.level[k]));
    let flock = c.name == GroupName::Flock;
    let people = matches!(c.name, GroupName::People | GroupName::School);
    c.yields = (c.yields - STEP_SECONDS).max(0.0);
    c.mood -= STEP_SECONDS;
    if c.mood <= 0.0 {
        // Each throw counts, also the one that is not used.
        let mut throw = |n: i32| {
            c.turns += 1;
            hash2(c.seed, c.turns * 8 + n, 972)
        };
        c.walking = c.name != GroupName::Monkeys && (!c.walking || c.name == GroupName::Mules || people);
        c.mood = if c.walking { 14.0 + throw(1) * 22.0 } else { 5.0 + throw(2) * 11.0 };
        // Now and then they cross.
        let often = if flock {
            0.15
        } else if people {
            0.06
        } else {
            0.3
        };
        if throw(3) < often && c.home.abs() < paved + 2.0 && line.kind[k] > RoadKind::FourLane {
            c.home = -c.home;
        }
    }
    let verge = (paved + level) / 2.0 + 0.1;
    let wanted = if c.yields > 0.0 { f64::from(c.side) * verge } else { c.home };
    c.aside += clamp(wanted - c.aside, -0.9 * STEP_SECONDS, 0.9 * STEP_SECONDS) * if c.yields > 0.0 { 2.4 } else { 1.0 };
    let pace = if flock { 0.85 } else { walkers[c.members[c.members.len() - 1]].kind.build().walk };
    // No further than the next bridge, tunnel or end of the road.
    let next = (k as i64 + i64::from(c.way) * 8).clamp(0, line.count as i64 - 1) as usize;
    if c.walking && line.built[next] == Built::Open && next > 4 && next + 5 < line.count {
        c.s += f64::from(c.way) * pace * STEP_SECONDS;
    }
    c.voice -= STEP_SECONDS;
    if c.voice > 0.0 {
        return;
    }
    let r = hash2(c.seed, tick, 973);
    c.voice = if flock { 0.8 + r * 2.4 } else { 4.0 + r * 11.0 };
    let w = &walkers[c.members[(hash2(c.seed, tick, 974) * c.members.len() as f64) as usize]];
    let bells = c.name == GroupName::Mules || (matches!(c.name, GroupName::Yaks | GroupName::Cattle | GroupName::Flock) && r < 0.4);
    if bells {
        say(Some(HappeningKind::Bell), w, 0.45, happenings);
    } else {
        say(w.kind.voice(), w, 0.35 + r * 0.3, happenings);
    }
}

/// One of them: toward its own place in the group, clear of its neighbours, and out of the way of the truck.
fn walk(mut w: Walker, own: usize, c: &Company, walkers: &[Walker], now: &Moment, happenings: &mut Happenings) -> Walker {
    let build = w.kind.build();
    let line = &now.land.roads[c.road];
    let k = sample_at(line, w.s);
    let (paved, level) = (f64::from(line.paved[k]), f64::from(line.level[k]));
    let (t, tick) = (&now.truck, now.tick);
    let flock = c.name == GroupName::Flock;
    let yields = c.yields > 0.0;
    let way = f64::from(c.way);
    w.was = w.at;
    w.fright = (w.fright - STEP_SECONDS).max(0.0);

    // Its own place, which wanders a little.
    let stray = if yields { ((level - paved) * 0.42 / c.spread.max(0.1)).min(1.0) } else { 1.0 };
    let mut to_s = c.s + w.ds - w.s;
    let to_a = c.aside + w.da * stray - w.aside;
    if flock && w.kind == CreatureName::Dog {
        to_s += (f64::from(tick) * 0.006 + f64::from(c.seed)).sin() * 5.0;
    }
    let still = !c.walking && !yields;
    let slack = if still { 1.3 } else { 0.35 };
    let far = hypot(to_s, to_a);
    let mut speed = if far < slack { 0.0 } else { (build.walk * if yields { 2.2 } else { 1.5 }).min((far - slack) * 1.4 + 0.25) };
    if c.walking && !yields {
        speed = (build.walk * 1.45).min(far * 0.9);
    }
    if w.kind == CreatureName::MonkeySit && w.fright <= 0.0 {
        speed = 0.0;
    }
    let (mut vs, mut va) = if far > 0.01 { ((to_s / far) * speed, (to_a / far) * speed) } else { (0.0, 0.0) };
    if c.walking && w.kind != CreatureName::MonkeySit {
        vs += way * if flock { 0.85 } else { build.walk } * if far < 3.0 { 1.0 } else { 0.4 } * 0.9;
    }

    // The truck. Sideways is measured from the line that it drives along.
    let (hx, hz) = (w.hx, w.hz);
    let (dx, dz) = (w.at.x - t.x, w.at.z - t.z);
    if dx.abs() < 45.0 && dz.abs() < 45.0 && (w.at.y - t.y).abs() < 6.0 {
        let back = if t.vx * t.fx + t.vz * t.fz < -0.3 { -1.0 } else { 1.0 };
        let ahead = (dx * t.fx + dz * t.fz) * back;
        let side = dx * t.fz - dz * t.fx;
        let half = HALF_WIDE + build.wide + 0.55;
        let reach = HALF_LONG + build.long + 0.7 + t.speed * NOTICE;
        if ahead > -HALF_LONG - build.long && ahead < reach && side.abs() < half + 0.25 {
            let (hs, ha) = (t.fx * hx + t.fz * hz, t.fx * hz - t.fz * hx);
            // To the nearer side, unless there is no road left on it.
            let mut to = if side >= 0.0 { 1.0 } else { -1.0 };
            let left = w.aside * js_sign(if hs == 0.0 { 1.0 } else { hs });
            if left * to > level - 0.5 && side.abs() < 0.8 {
                to = -to;
            }
            let rushes = t.speed > 2.5;
            let fast = if rushes { build.run } else { (build.walk * 1.6).max(1.8) };
            // Left of the truck, in the directions of the road.
            let (ls, la) = (-ha * to, hs * to);
            vs = ls * fast + vs * 0.3;
            va = la * fast;
            if w.fright <= 0.0 && rushes {
                if hash2(tick, (w.look * 997.0) as i32, 975) < 0.22 {
                    say(w.kind.voice(), &w, 0.8, happenings);
                }
                if hash2(tick, (w.look * 991.0) as i32, 976) < 0.12 {
                    say(Some(HappeningKind::Hooves), &w, 0.6, happenings);
                }
            }
            if rushes {
                w.fright = w.fright.max(0.9);
            }
        }
    }
    // Other vehicles: out of their way, and never into their side.
    let (mut wall, mut past) = (0.0, 0.0);
    for &k in &c.passing {
        let v = &now.flow.vehicles[k];
        if !v.here || v.road != c.road {
            continue;
        }
        let half = v.kind.length / 2.0 + build.long;
        let ahead = (w.s - v.along) * v.way();
        if ahead < -half - 0.3 || ahead > half + 1.2 + v.speed() * 1.5 {
            continue;
        }
        let middle = v.way() * v.out;
        let band = v.kind.width / 2.0 + build.wide + 0.2;
        let off = w.aside - middle;
        if off.abs() > band + 0.8 {
            continue;
        }
        let to = if off >= 0.0 { 1.0 } else { -1.0 };
        if off.abs() >= band {
            if va * to < 0.0 {
                va = 0.0;
            }
        } else {
            va = to * if v.speed() > 1.5 { build.run * 0.8 } else { (build.walk * 1.5).max(1.6) };
            if v.speed() > 3.0 {
                w.fright = w.fright.max(0.5);
            }
        }
        if ahead.abs() < half {
            (wall, past) = (middle + to * (band - 0.12), to);
        }
    }
    // Neighbours keep a little apart. Half of them look around in each tick.
    if w.turn(tick, 2) {
        (w.ps, w.pa) = (0.0, 0.0);
        let eager = if w.fright > 0.0 { 2.6 } else { 1.3 };
        for &m in &c.members {
            let o = &walkers[m];
            let a = w.s - o.s;
            if !(-2.2..=2.2).contains(&a) || m == own {
                continue;
            }
            let b = w.aside - o.aside;
            let other = o.kind.build();
            let room = (build.wide + other.wide) * 1.25 + (build.long + other.long) * 0.22;
            let d2 = a * a + b * b;
            if d2 > room * room || d2 < 1e-6 {
                continue;
            }
            let d = d2.sqrt();
            let push = ((room - d) / (room * d)) * eager;
            w.ps += a * push;
            w.pa += b * push;
        }
    }
    vs += w.ps;
    va += w.pa;
    let quick = 1.0 - (-(if w.fright > 0.0 { 12.0 } else { 4.0 }) * STEP_SECONDS).exp();
    w.vs += (vs - w.vs) * quick;
    w.va += (va - w.va) * quick;
    if hypot(w.vs, w.va) < 0.07 && w.fright <= 0.0 {
        (w.vs, w.va) = (0.0, 0.0);
    }
    let edge = level - 0.25 + if w.fright > 0.0 { 0.6 } else { 0.0 };
    w.s = clamp(w.s + w.vs * STEP_SECONDS, 4.0, (line.count - 2) as f64 * ROAD_STEP);
    w.aside += w.va * STEP_SECONDS;
    if w.aside.abs() > edge {
        w.aside += clamp(js_sign(w.aside) * edge - w.aside, -1.5 * STEP_SECONDS, 1.5 * STEP_SECONDS);
    }
    if past != 0.0 && (w.aside - wall) * past < 0.0 {
        w.aside += clamp(wall - w.aside, -9.0 * STEP_SECONDS, 9.0 * STEP_SECONDS);
    }
    stand(now.land, now.map, now.origin, &mut w, c.road, false);

    // Whatever happens, nobody is ever under the truck.
    let (ex, ez) = (w.at.x - t.x, w.at.z - t.z);
    let ahead = ex * t.fx + ez * t.fz;
    let side = ex * t.fz - ez * t.fx;
    let out = HALF_WIDE + build.wide - side.abs();
    if out > 0.0 && ahead.abs() < HALF_LONG + build.long && (w.at.y - t.y).abs() < 3.5 {
        // The heavy ones step aside, unless the truck was set down right on top of them.
        let under = ahead.abs() < 1.5 && side.abs() < 0.95;
        let to = if side >= 0.0 { 1.0 } else { -1.0 } * if build.solid && !under { out.min(2.4 * STEP_SECONDS) } else { out };
        let (px, pz) = (t.fz * to, -t.fx * to);
        w.s += px * w.hx + pz * w.hz;
        w.aside += px * w.hz - pz * w.hx;
        w.at.x += px;
        w.at.z += pz;
        w.fright = w.fright.max(0.8);
    }

    // Which way it faces, and how its legs go.
    let (mx, mz) = (w.at.x - w.was.x, w.at.z - w.was.z);
    let moved = hypot(mx, mz);
    w.pace += (moved / STEP_SECONDS - w.pace) * 0.15;
    w.gone += moved;
    if w.pace > 0.18 && moved > 1e-5 {
        let turn = mx.atan2(mz) - w.yaw;
        w.yaw += turn.sin().atan2(turn.cos()) * (if w.fright > 0.0 { 9.0 } else { 4.5 } * STEP_SECONDS).min(1.0);
    }
    if w.turn(tick, 6) {
        let l = build.long * 0.7;
        let (x, z) = (w.yaw.sin() * l, w.yaw.cos() * l);
        let climb = (ground(now.map, w.at.x + x, w.at.z + z, w.at.y) - ground(now.map, w.at.x - x, w.at.z - z, w.at.y)) / (2.0 * l);
        // People stand upright on any slope.
        w.slope += (if l < 0.25 { 0.0 } else { clamp(climb, -0.45, 0.45) } - w.slope) * 0.4;
    }
    let grazes = matches!(w.kind, CreatureName::Sheep | CreatureName::Goat | CreatureName::CowWalk | CreatureName::Yak);
    let hungry = still && w.pace < 0.25 && w.fright <= 0.0 && grazes && hash2((w.look * 4096.0) as i32, c.turns, 977) < 0.65;
    w.graze += clamp(if hungry { 1.0 } else { 0.0 } - w.graze, -1.6 * STEP_SECONDS, 0.9 * STEP_SECONDS);
    w
}

/// Height of the ground at a place in the window, or `otherwise` beyond it.
fn ground(map: &GameMap, x: f64, z: f64, otherwise: f64) -> f64 {
    let half = map.size / 2.0 - 1.0;
    let y = if x.abs() < half && z.abs() < half { map.height_at(x, z) } else { otherwise };
    if (y - otherwise).abs() < 1.6 {
        y
    } else {
        otherwise
    }
}

/// Works out where someone stands in the window from their place on the road.
fn stand(land: &Land, map: &GameMap, origin: (f64, f64), w: &mut Walker, road: usize, fresh: bool) {
    let spot = RoadNet::new(land).spot(road, w.s, w.aside);
    w.at.x = spot.x - origin.0;
    w.at.z = spot.z - origin.1;
    w.at.y = ground(map, w.at.x, w.at.z, spot.y);
    w.hx = spot.hx;
    w.hz = spot.hz;
    if fresh {
        w.yaw = spot.hx.atan2(spot.hz) + w.turned;
        w.was = w.at;
    }
}
