//! Everyone else on the roads of the journey.
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, OnceLock};

use world::{hash2, js_round, line_of, sample_of, Built, Land, LayUse, Quat, RoadKind, RoadLine, RoadNet, Spot, Vec3, REAL_HEIGHT, ROAD_SHAPES, ROAD_STEP};

use super::crossings::{Crossing, Crossings, Curve, Way};
use crate::clock::STEP_SECONDS;
use crate::math::{clamp, multiply_quat};
use crate::physics::Physics;
use crate::traffic::{f, lean, Mode, Vehicle, VehicleName, REACH, RETURN_SECONDS, VEHICLE_STATE_SIZE};
use crate::world::SimWorld;

/// Names in the order of the tables below.
const NAMES: [VehicleName; 6] = [VehicleName::Bus, VehicleName::Lorry, VehicleName::Jeep, VehicleName::Car, VehicleName::Pickup, VehicleName::Bike];
const fn nth(name: VehicleName) -> usize {
    match name {
        VehicleName::Bus => 0,
        VehicleName::Lorry => 1,
        VehicleName::Jeep => 2,
        VehicleName::Car => 3,
        VehicleName::Pickup => 4,
        VehicleName::Bike => 5,
    }
}

/// Vehicles that can be on the road at once.
const POOL: [usize; 6] = [7, 15, 9, 14, 6, 9];
/// Vehicles per metre of each kind of road at the busiest time of day, both ways together.
const DENSITY: [f64; 6] = [1.0 / 27.0, 1.0 / 36.0, 1.0 / 62.0, 1.0 / 95.0, 1.0 / 260.0, 1.0 / 1700.0];
/// How common each vehicle is on each kind of road.
const MIX: [[f64; 6]; 6] = [
    [9.0, 26.0, 14.0, 34.0, 9.0, 8.0],
    [10.0, 27.0, 13.0, 28.0, 9.0, 13.0],
    [12.0, 24.0, 16.0, 24.0, 10.0, 14.0],
    [11.0, 20.0, 25.0, 18.0, 12.0, 14.0],
    [4.0, 22.0, 34.0, 4.0, 14.0, 22.0],
    [0.0, 0.0, 45.0, 0.0, 15.0, 40.0],
];
/// Share of the usual speed of a road at which each one likes to go.
const HASTE: [f64; 6] = [0.96, 0.76, 1.08, 1.12, 0.98, 1.02];
/// How much a climb slows them down.
const LOADED: [f64; 6] = [3.6, 5.2, 0.8, 1.2, 1.4, 0.8];
/// Seconds they keep to whoever is in front.
const HEADWAY: [f64; 6] = [1.15, 1.5, 1.0, 1.0, 1.15, 0.8];

/// Metres from the player at which vehicles come and go.
const BORN: [f64; 2] = [430.0, 640.0];
const GONE: f64 = 760.0;
/// Metres around the player that are left free when a drive starts.
const FRONT: f64 = 34.0;
const BRAKE: f64 = 2.3;
const HARDEST: f64 = 7.8;
const ELBOW: f64 = 0.24;
/// Metres ahead at which drivers look for something in the way.
const SIGHT: f64 = 130.0;
/// Seconds after which nobody expects a truck that stands on the road to drive on.
const PARKED: f64 = 4.0;
/// Metres sideways for each metre ahead, at the sharpest.
const SHARPEST: f64 = 0.42;
/// Side force of a change of lane, in m/s², and of one in a hurry.
const GENTLE: f64 = 1.2;
const BRISK: f64 = 2.3;
/// The same on the way round a corner.
const CORNER: f64 = 2.4;
/// How far wheels turn, as the tangent of their angle.
const CIRCLE: f64 = 0.62;
/// How quickly drivers step on the brake, and off it or on the throttle, in m/s³.
const STAMP: f64 = 16.0;
const EASY: f64 = 5.0;
/// Steepest side force, for 1 m/s² of lean, while braking gently for a bend.
const EASE: f64 = 1.5;

#[inline]
fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

/// The sample of a road that is nearest to a place along it.
#[inline]
fn sample_at(line: &RoadLine, s: f64) -> usize {
    clamp(js_round(s / ROAD_STEP), 0.0, (line.count - 1) as f64) as usize
}

/// The sample `by` further on, kept on the road.
#[inline]
fn shifted(line: &RoadLine, i: usize, by: i32) -> usize {
    (i as i64 + i64::from(by)).clamp(0, line.count as i64 - 1) as usize
}

/// Anything on the roads that drivers must allow for, in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Being {
    /// -1 where it is on no road.
    pub road: i32,
    /// Metres along its road, and left of the middle for someone going toward higher samples.
    pub s: f64,
    pub aside: f64,
    /// Along the road toward higher samples, in m/s.
    pub speed: f64,
    pub half_length: f64,
    pub half_width: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vz: f64,
    /// Its place in `vehicles`, for one of these, and which way that one drives.
    pub user: Option<u32>,
    pub way: Way,
    /// True for the players' trucks.
    pub guest: bool,
    /// True for things that will not go away by themselves.
    pub fixed: bool,
}

impl Being {
    pub const fn new(user: Option<u32>) -> Self {
        Self { road: -1, s: 0.0, aside: 0.0, speed: 0.0, half_length: 2.0, half_width: 0.95, x: 0.0, y: 0.0, z: 0.0, vx: 0.0, vz: 0.0, user, way: 0, guest: false, fixed: false }
    }
}

/// A bus stop, or a tea stall that a driver has set his heart on.
#[derive(Clone, Copy, Debug)]
pub struct Halt {
    pub s: f64,
    pub out: f64,
    pub seconds: f64,
    pub arrived: bool,
}

/// One end of a turn: a road, the way it is driven, and the place on it.
#[derive(Clone, Copy, Debug)]
pub struct TurnEnd {
    pub road: usize,
    pub way: Way,
    pub s: f64,
    pub out: f64,
}

/// On its way from one road to another.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub to: Crossing,
    pub road: usize,
    pub curve: Option<Curve>,
    /// Metres along the curve, below zero before it starts.
    pub gone: f64,
    /// Where the old road was left, and the new one is met.
    pub a: TurnEnd,
    pub b: TurnEnd,
    pub entered: bool,
    /// Speed at which it is comfortable.
    pub pace: f64,
}

/// The way on from the end of a stretch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chosen {
    Nothing,
    End,
    Way(Crossing),
}

/// One temperament per journey, never re-rolled during a manoeuvre.
/// The ordinary range matches the original journey simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Temper { Regular, Brisk, Impatient }

impl Temper {
    fn choose(name: VehicleName, draw: f64) -> Self {
        if !matches!(name, VehicleName::Car | VehicleName::Jeep | VehicleName::Bike) { return Self::Regular; }
        if draw < 0.04 { Self::Impatient } else if draw < 0.29 { Self::Brisk } else { Self::Regular }
    }

    fn urgency(self, road: RoadKind, grip: f64) -> f64 {
        if road > RoadKind::Hill { return 0.; }
        let amount = match self { Self::Regular => 0., Self::Brisk => 0.48, Self::Impatient => 1. };
        amount * clamp((grip - 0.76) / 0.24, 0., 1.) * if road == RoadKind::Hill { 0.65 } else { 1. }
    }
}

/// One vehicle of the pool, with whatever its driver has in mind.
pub struct RoadUser {
    pub vehicle: Vehicle,
    pub road: usize,
    pub dir: Way,
    /// Metres along its road. The 32 bits of the state are too coarse for a road of 60 km.
    pub along: f64,
    /// Metres left of the middle, as its driver sees it.
    pub out: f64,
    /// Which lane it wants, counted from the middle.
    pub lane: usize,
    /// What makes this driver faster or slower than others.
    pub haste: f64,
    temper: Temper,
    /// Seconds until lanes are thought about again.
    pub mull: f64,
    /// Driving on the wrong side to get past something.
    pub passing: bool,
    /// Seconds for which it lets others by.
    pub polite: f64,
    /// Standing at the edge of the road with its hazard lights on.
    pub broken: bool,
    pub halt: Option<Halt>,
    pub stretch: usize,
    pub turn: Option<Turn>,
    /// Whether the way on from the end of this stretch has been chosen.
    pub chosen: Chosen,
    /// Seconds for which nobody has needed a horn.
    pub quiet: f64,
    /// Radians each second by which it turns away from its lane, and how hard it speeds up or brakes, in m/s².
    veer: f64,
    push: f64,
    /// How others see it. The original calls this `self`.
    pub being: Being,
}

impl Deref for RoadUser {
    type Target = Vehicle;
    fn deref(&self) -> &Vehicle {
        &self.vehicle
    }
}
impl DerefMut for RoadUser {
    fn deref_mut(&mut self) -> &mut Vehicle {
        &mut self.vehicle
    }
}

impl RoadUser {
    fn new(index: usize, name: VehicleName, physics: &mut Physics) -> Self {
        Self {
            vehicle: Vehicle::new(index, name, 1, physics),
            road: 0,
            dir: 1,
            along: 0.0,
            out: 0.0,
            lane: 0,
            haste: 1.0,
            temper: Temper::Regular,
            mull: 0.0,
            passing: false,
            polite: 0.0,
            broken: false,
            halt: None,
            stretch: 0,
            turn: None,
            chosen: Chosen::Nothing,
            quiet: 0.0,
            veer: 0.0,
            push: 0.0,
            being: Being::new(Some(index as u32)),
        }
    }

    /// The way it drives, as a number to multiply with.
    #[inline]
    pub fn way(&self) -> f64 {
        f64::from(self.dir)
    }

    #[inline]
    fn get(&self, k: usize) -> f64 {
        f64::from(self.vehicle.state[k])
    }

    #[inline]
    fn set(&mut self, k: usize, v: f64) {
        self.vehicle.state[k] = v as f32;
    }

    /// The curve that it follows through a junction, if it is on one.
    #[inline]
    pub fn curve(&self) -> Option<&Curve> {
        self.turn.as_ref().and_then(|t| t.curve.as_ref())
    }

    /// Turns the wheel so that the vehicle comes to point `angle` away from its lane, as fast as its driver, its tyres and
    /// its turning circle allow. `force` is the most that passengers have to bear, in m/s². `speed` is below zero in reverse.
    fn bear(&mut self, angle: f64, speed: f64, force: f64) {
        let pace = speed.abs();
        let most = (force / pace.max(0.5)).min(pace * CIRCLE / self.kind.wheelbase).min(0.6);
        let drift = self.get(f::DRIFT);
        let wanted = clamp((angle - drift) * 4.0, -most, most);
        // Hands take a moment to turn the wheel, and it has to be straight again by the time that it points the right way.
        let hands = (most * 3.5).max(0.12) * STEP_SECONDS;
        self.veer = clamp(self.veer + clamp(wanted - self.veer, -hands, hands), -most, most);
        self.set(f::DRIFT, drift + self.veer * STEP_SECONDS);
    }

    /// Which of its indicators the driver has on, left and right. Both together are hazard lights.
    pub fn signal(&self) -> [bool; 2] {
        if self.broken || self.mode() == Mode::Loose || self.waiting() > 6.0 && self.halt.is_none() && self.turn.is_none() {
            return [true; 2];
        }
        if self.mode() == Mode::Return {
            return [false, true];
        }
        if let Some(turn) = self.turn.as_ref().filter(|t| !t.to.through) {
            if (turn.a.s - self.along) * self.way() < 45.0 || turn.curve.is_some() {
                return [turn.to.angle > 0.0, turn.to.angle <= 0.0];
            }
        }
        if let Some(halt) = &self.halt {
            // Out again to the right once the stop is nearly over.
            return if halt.arrived { [false, halt.seconds < 2.0] } else { [true, false] };
        }
        if self.passing {
            return [false, self.out > -0.6];
        }
        // On its way across to another lane, or back from the wrong side.
        let drift = self.get(f::DRIFT);
        [drift > 0.035 && self.speed() > 2.0, drift < -0.035 && self.speed() > 2.0]
    }

    /// Whether it is about to leave its road.
    fn leaves(&self) -> bool {
        self.turn.as_ref().is_some_and(|t| !t.to.through)
    }

    fn is(&self, o: &Being) -> bool {
        o.user == self.being.user
    }
}

/// Where somebody looks from, in the world, so that nobody comes or goes before their eyes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    pub eye: Vec3,
    /// A unit vector, and the cosine of the angle from it beyond which nothing is on screen.
    pub forward: Vec3,
    pub edge: f64,
}

/// Metres at which vehicles may come and go in full view, where they are a few pixels high and fade.
const FAINT: f64 = 560.0;
/// Metres at which they may come where nobody can see them.
const HIDDEN: f64 = 240.0;

impl Gaze {
    /// Whether a vehicle at a place would be off screen or behind a hill.
    pub fn misses(&self, land: &Land, x: f64, y: f64, z: f64) -> bool {
        let (dx, dy, dz) = (x - self.eye.x, y + 2.0 - self.eye.y, z - self.eye.z);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        // A long vehicle reaches into the picture, or throws its shadow there.
        if d < 60.0 {
            return false;
        }
        if dx * self.forward.x + dy * self.forward.y + dz * self.forward.z < self.edge * d {
            return true;
        }
        let steps = clamp(d / 14.0, 8.0, 40.0) as i32;
        (1..steps).any(|k| {
            let t = f64::from(k) / f64::from(steps);
            land.height_at(self.eye.x + dx * t, self.eye.z + dz * t, &[]) > self.eye.y + dy * t + 1.0
        })
    }
}

/// What is ahead of somebody.
#[derive(Clone, Copy, Debug)]
pub struct Ahead {
    pub gap: f64,
    /// Along the way that was asked for.
    pub speed: f64,
    /// Which one it is, for [`RoadTraffic::may_pass`] and [`RoadTraffic::being`].
    pub other: Option<usize>,
}

#[derive(Clone, Copy)]
struct Look {
    gap: f64,
    other: Option<usize>,
}

/// Everyone on the roads around the player: a few dozen vehicles, wherever in the mountains or plains that is.
pub struct RoadTraffic {
    pub vehicles: Vec<RoadUser>,
    /// Enable native driver profiles for new arrivals. Off for reference journey replays.
    pub varied_drivers: bool,
    /// Local services use the existing vehicle pool and stop on the correct side.
    pub bus_service: bool,
    next_service: i32,
    /// Things on the road that are not vehicles, for anyone who wants to put something there.
    pub obstacles: Vec<Being>,
    /// Fallen rocks. They belong to `Rockfall`.
    pub rocks: Vec<Being>,
    /// Animals and people on foot, who are noted afresh in every tick by `Wayfarers`.
    pub walkers: Vec<Being>,
    /// 0 to 1, for how busy the hour is.
    pub bustle: f64,
    /// Share of dry grip that is left, which makes drivers careful.
    pub grip: f64,
    /// Place in the world that traffic gathers around, if it is not the first truck.
    pub focus: Option<(f64, f64)>,
    /// Whoever looks. Without it, vehicles come and go by distance alone, as in the original.
    pub gaze: Option<Gaze>,
    scene: Scene,
    /// Seconds for which each of the trucks has stood still.
    stood: Vec<f64>,
    near: Vec<Vec3>,
    pieces: Vec<u32>,
    /// Numbers for chance, so that every drive from the same place meets the same traffic.
    luck: i32,
    wanted: usize,
}

/// What every driver can see: the roads, and everyone on them as they were at the start of the tick.
struct Scene {
    land: Arc<Land>,
    crossings: Crossings,
    limits: Vec<OnceLock<Box<[f32]>>>,
    beings: Vec<Being>,
    guests: Vec<Being>,
    tick: i32,
    grip: f64,
    /// Middle of the window in the world.
    origin: (f64, f64),
}

impl RoadTraffic {
    pub fn new(land: Arc<Land>, sim: &mut SimWorld) -> Self {
        let mut vehicles = Vec::with_capacity(POOL.iter().sum());
        for (name, count) in NAMES.into_iter().zip(POOL) {
            for _ in 0..count {
                vehicles.push(RoadUser::new(vehicles.len(), name, &mut sim.physics));
            }
        }
        for v in &mut vehicles {
            retire(v, &mut sim.physics);
        }
        let scene = Scene {
            crossings: Crossings::new(land.clone()),
            limits: land.roads.iter().map(|_| OnceLock::new()).collect(),
            beings: Vec::with_capacity(160),
            guests: Vec::with_capacity(8),
            tick: 0,
            grip: 1.0,
            origin: sim.origin,
            land,
        };
        Self {
            vehicles,
            varied_drivers: false,
            bus_service: false,
            next_service: 0,
            obstacles: Vec::new(),
            rocks: Vec::with_capacity(16),
            walkers: Vec::with_capacity(48),
            bustle: 1.0,
            grip: 1.0,
            focus: None,
            gaze: None,
            scene,
            stood: Vec::with_capacity(8),
            near: Vec::with_capacity(8),
            pieces: Vec::with_capacity(4096),
            luck: 0,
            wanted: 0,
        }
    }

    pub fn crossings(&self) -> &Crossings {
        &self.scene.crossings
    }

    /// One of those that drivers saw in the last tick.
    pub fn being(&self, k: usize) -> &Being {
        &self.scene.beings[k]
    }

    /// Fills the roads around a place, as though everyone had been driving there all along.
    pub fn settle(&mut self, sim: &mut SimWorld, x: f64, z: f64) {
        self.scene.grip = self.grip;
        self.scene.origin = sim.origin;
        for v in &mut self.vehicles {
            retire(v, &mut sim.physics);
        }
        self.refresh(x, z);
        if self.bus_service && self.wanted > 0 {
            self.dispatch(sim, x, z, true);
        }
        for _ in 0..400 {
            if self.active() >= self.wanted {
                break;
            }
            self.arrive(sim, x, z, FRONT, BORN[1]);
        }
    }

    pub fn active(&self) -> usize {
        self.vehicles.iter().filter(|v| v.here).count()
    }

    /// Takes everyone off the roads at once.
    pub fn clear(&mut self, sim: &mut SimWorld) {
        for v in &mut self.vehicles {
            retire(v, &mut sim.physics);
        }
    }

    /// Takes everyone off the road around a place, for somebody who is about to be put there.
    pub fn make_way(&mut self, sim: &mut SimWorld, x: f64, z: f64, around: f64) {
        for v in &mut self.vehicles {
            if v.here && hypot(v.being.x - x, v.being.z - z) < around + v.kind.length / 2.0 {
                retire(v, &mut sim.physics);
            }
        }
    }

    /// Moves everything along with a world that has been given a new middle.
    pub fn rebase(&mut self, sim: &mut SimWorld, dx: f64, dz: f64) {
        for v in &mut self.vehicles {
            v.position.x += dx;
            v.position.z += dz;
            if v.mode() == Mode::Lane {
                continue;
            }
            let (x, z) = (v.get(f::POSE) + dx, v.get(f::POSE + 2) + dz);
            v.set(f::POSE, x);
            v.set(f::POSE + 2, z);
            if v.mode() == Mode::Loose && sim.physics.body(v.body).is_enabled() {
                v.write(&mut sim.physics);
            }
        }
    }

    /// Someone at a place sounds a horn. Whoever is just ahead of them makes room.
    pub fn hear(&mut self, x: f64, z: f64) {
        let Some(g) = self.scene.guests.iter().find(|b| hypot(b.x - x, b.z - z) < 3.0) else { return };
        if g.road < 0 {
            return;
        }
        let tick = self.scene.tick;
        for v in &mut self.vehicles {
            if !v.here || v.mode() != Mode::Lane || v.road as i32 != g.road {
                continue;
            }
            let ahead = (v.along - g.s) * v.way();
            if ahead > 0.0 && ahead < 34.0 && v.polite <= 0.0 && hash2(tick, v.index as i32, 931) < 0.8 {
                v.polite = 6.0 + hash2(tick, v.index as i32, 932) * 4.0;
            }
        }
    }

    /// What is ahead of a place on the road, for a driver who is not one of these.
    pub fn ahead(&self, road: usize, s: f64, way: Way, aside: f64, half: f64, range: f64) -> Ahead {
        let w = f64::from(way);
        let mut out = Ahead { gap: range, speed: 0.0, other: None };
        for (k, o) in self.scene.beings.iter().enumerate() {
            if o.road != road as i32 || o.guest {
                continue;
            }
            let d = (o.s - s) * w;
            if d <= 0.0 || (o.aside - aside).abs() > o.half_width + half + 0.3 {
                continue;
            }
            if d - o.half_length < out.gap {
                out = Ahead { gap: d - o.half_length, speed: o.speed * w, other: Some(k) };
            }
        }
        out
    }

    /// Whether a driver who is not one of these could get past what is in front on the wrong side of the road.
    pub fn may_pass(&self, road: usize, s: f64, way: Way, speed: f64, gap: f64, other: usize) -> bool {
        let line = &self.scene.land.roads[road];
        let w = f64::from(way);
        let front = &self.scene.beings[other];
        let slow = (front.speed * w).max(0.0);
        let pace = if slow < 0.6 { 5.0 } else { speed.max(slow + 4.0) };
        let seconds = (gap + front.half_length * 2.0 + 12.0) / (pace - slow).max(1.8) + 1.0;
        let far = pace * seconds;
        let mut turned = 0.0;
        let mut d = 0.0;
        while d < far.min(300.0) {
            turned += f64::from(line.bend[sample_at(line, s + d * w)]) * ROAD_STEP;
            if f64::abs(turned) > 0.75 && d > 24.0 {
                return false;
            }
            d += ROAD_STEP;
        }
        let lane = ROAD_SHAPES[line.kind[sample_at(line, s)] as usize].lanes[0];
        for (k, o) in self.scene.beings.iter().enumerate() {
            if k == other || o.road != road as i32 || o.guest {
                continue;
            }
            let ahead = (o.s - s) * w;
            let blocked = if o.speed * w < -0.6 { ahead > 0.0 && ahead < far + 15.0 * seconds } else { ahead > -6.0 && ahead < far && (o.aside * w + lane).abs() < o.half_width + 1.2 };
            if blocked {
                return false;
            }
        }
        true
    }

    /// Moves every driver on by one tick, and hands nearby vehicles to the physics world. Call it between
    /// `SimWorld::begin_step` and `finish_step`.
    pub fn drive(&mut self, sim: &mut SimWorld) {
        let scene = &mut self.scene;
        scene.tick = scene.tick.wrapping_add(1);
        scene.grip = self.grip;
        scene.origin = sim.origin;
        self.near.clear();
        for (n, truck) in sim.trucks.iter().enumerate() {
            let (p, l) = (truck.position(&sim.physics), truck.linvel(&sim.physics));
            self.near.push(p);
            if n == scene.guests.len() {
                scene.guests.push(Being { guest: true, ..Being::new(None) });
                self.stood.push(0.0);
            }
            let stood = &mut self.stood[n];
            *stood = if hypot(l.x, l.z) < 0.3 { *stood + STEP_SECONDS } else { 0.0 };
            scene.guests[n] = Being { fixed: *stood > PARKED, ..scene.admit(&p, &l) };
        }
        scene.guests.truncate(self.near.len());
        self.stood.truncate(self.near.len());
        if let (Some(&focus), 0) = (self.near.first(), self.scene.tick % 6) {
            let (ox, oz) = sim.origin;
            let (x, z) = self.focus.unwrap_or((focus.x + ox, focus.z + oz));
            self.populate(sim, x, z);
        }

        let Self { vehicles, scene, near, .. } = self;
        scene.beings.clear();
        for v in vehicles.iter_mut().filter(|v| v.here) {
            scene.note(v);
            scene.beings.push(v.being);
        }
        scene.beings.extend_from_slice(&scene.guests);
        scene.beings.extend_from_slice(&self.obstacles);
        scene.beings.extend_from_slice(&self.rocks);
        scene.beings.extend_from_slice(&self.walkers);
        for v in vehicles.iter_mut().filter(|v| v.here) {
            let timer = v.get(f::TIMER) + STEP_SECONDS;
            v.set(f::TIMER, timer);
            v.flash = (v.flash - STEP_SECONDS).max(0.0);
            match v.mode() {
                Mode::Lane => scene.steer(v),
                Mode::Loose => scene.recover(v, near, &mut sim.physics),
                Mode::Return if v.get(f::TIMER) >= RETURN_SECONDS => v.enter(&mut sim.physics, Mode::Lane),
                Mode::Return => {}
            }
        }
        for v in vehicles.iter_mut().filter(|v| v.here) {
            scene.present(v, near, &mut sim.physics);
        }
    }

    /// Reads back what the physics step did, and spots anything that was hit.
    pub fn after_step(&mut self, sim: &mut SimWorld) {
        for v in &mut self.vehicles {
            if !v.here || !sim.physics.body(v.body).is_enabled() {
                continue;
            }
            if v.mode() == Mode::Loose || v.knocked(&mut sim.physics) {
                v.read(&sim.physics);
                (v.position, v.rotation) = self.scene.pose(v);
            }
        }
    }

    // --- Coming and going -------------------------------------------------------------------------------------------

    fn populate(&mut self, sim: &mut SimWorld, x: f64, z: f64) {
        if self.scene.tick % 30 == 0 {
            self.refresh(x, z);
        }
        let (ox, oz) = sim.origin;
        let (gaze, land) = (self.gaze, self.scene.land.clone());
        let unseen = |v: &RoadUser, d: f64| gaze.is_none_or(|g| d > GONE || g.misses(&land, v.position.x + ox, v.position.y, v.position.z + oz));
        for v in self.vehicles.iter_mut().filter(|v| v.here) {
            let d = hypot(v.position.x + ox - x, v.position.z + oz - z);
            if (d > GONE
                || (v.chosen == Chosen::End && v.speed() < 0.2 && d > 130.0 && !v.broken)
                || (v.mode() == Mode::Loose && d > 170.0 && v.get(f::TIMER) > 12.0)
                || (!v.broken && v.waiting() > 24.0 && d > 140.0))
                && unseen(v, d)
            {
                retire(v, &mut sim.physics);
            }
        }
        if self.bus_service && self.scene.tick >= self.next_service && self.active() < self.wanted {
            self.dispatch(sim, x, z, false);
        }
        let active = self.active();
        if active < self.wanted {
            // Somebody who flies outruns the traffic, which then has to come more quickly.
            let tries = if gaze.is_some() { (self.wanted - active).div_ceil(4).min(6) } else { 1 };
            for _ in 0..tries {
                self.arrive(sim, x, z, if gaze.is_some() { HIDDEN } else { BORN[0] }, BORN[1]);
            }
        } else if active > self.wanted + 6 {
            // An evening empties the roads slowly, out of sight.
            let away = |v: &RoadUser| hypot(v.position.x + ox - x, v.position.z + oz - z);
            if let Some(far) = self.vehicles.iter_mut().find(|v| v.here && away(v) > BORN[0] && (away(v) > FAINT || unseen(v, away(v)))) {
                retire(far, &mut sim.physics);
            }
        }
    }

    /// Counts how many vehicles the roads around here should carry.
    fn refresh(&mut self, x: f64, z: f64) {
        let land = &self.scene.land;
        let mut sum = 0.0;
        let r = BORN[1];
        land.road_index.within(x - r, z - r, x + r, z + r, &mut self.pieces);
        self.pieces.retain(|&piece| {
            let road = &land.roads[line_of(piece)];
            let i = sample_of(piece);
            let (dx, dz) = (road.x[i] - x, road.z[i] - z);
            if dx * dx + dz * dz > r * r {
                return false;
            }
            sum += DENSITY[road.kind[i] as usize] * ROAD_STEP;
            true
        });
        self.wanted = (self.vehicles.len() - 3).min(js_round(sum * self.bustle) as usize);
    }

    /// Tries once to put a vehicle on the road somewhere between two distances from a place.
    fn arrive(&mut self, sim: &mut SimWorld, x: f64, z: f64, from: f64, to: f64) {
        if self.pieces.is_empty() {
            return;
        }
        self.luck += 1;
        let chance = |k: i32| hash2(self.luck, k, 941);
        let piece = self.pieces[(chance(1) * self.pieces.len() as f64) as usize];
        let (road, i) = (line_of(piece), sample_of(piece));
        let scene = &self.scene;
        let line = &scene.land.roads[road];
        let kind = line.kind[i];
        if chance(2) > DENSITY[kind as usize] / DENSITY[0] || i < 4 || i + 5 > line.count {
            return;
        }
        let d = hypot(line.x[i] - x, line.z[i] - z);
        if d < from || d > to {
            return;
        }
        if self.gaze.is_some_and(|g| from >= HIDDEN && d < FAINT && !g.misses(&scene.land, line.x[i], line.y[i], line.z[i])) {
            return;
        }
        let name = pick(kind, line.y[i] * REAL_HEIGHT, chance(3));
        self.spawn(sim, road, i, name, None);
    }

    /// On a cut, let a scheduled bus already be on its way. During play
    /// introduce it only at the far boundary or out of sight like other traffic.
    fn dispatch(&mut self, sim: &mut SimWorld, x: f64, z: f64, cut: bool) {
        let land = self.scene.land.clone();
        self.next_service = self.scene.tick.saturating_add(180);
        let stop = world::sites_of(&land).all.iter()
            .filter(|s| s.kind == world::SiteKind::Shelter && hypot(s.x - x, s.z - z) < 350.)
            .min_by(|a,b| hypot(a.x - x, a.z - z).total_cmp(&hypot(b.x - x, b.z - z)));
        let Some(stop) = stop else { return };
        let Some(road) = stop.road else { return };
        let line = &land.roads[road];
        if self.vehicles.iter().any(|v| v.here && v.name == VehicleName::Bus && v.road == road &&
            v.dir == stop.side && (-15.0..430.0).contains(&((stop.sample as f64 * ROAD_STEP - v.along) * v.way()))) {
            return;
        }
        let start = if cut { 23 } else { 68 };
        for back in (start..=165).step_by(9) {
            let Some(i) = stop.sample.checked_add_signed(-back * stop.side as isize) else { continue };
            if i < 4 || i + 5 >= line.count || line.built[i] != Built::Open { continue; }
            let distance = hypot(line.x[i] - x, line.z[i] - z);
            if distance < (if cut { FRONT } else { HIDDEN }) || distance > BORN[1] { continue; }
            if !cut && distance < FAINT && self.gaze.is_some_and(|g| !g.misses(&land, line.x[i], line.y[i], line.z[i])) { continue; }
            self.luck += 1;
            if self.spawn(sim, road, i, VehicleName::Bus, Some(stop.side)) {
                self.next_service = self.scene.tick.saturating_add(60 * 105);
                return;
            }
        }
    }

    fn spawn(&mut self, sim: &mut SimWorld, road: usize, i: usize, name: VehicleName, service: Option<Way>) -> bool {
        let chance = |k: i32| hash2(self.luck, k, 941);
        let scene = &self.scene;
        let line = &scene.land.roads[road];
        let kind = line.kind[i];
        let Some(at) = self.vehicles.iter().position(|u| !u.here && u.name == name) else { return false };

        let lanes = ROAD_SHAPES[kind as usize].lanes;
        let v = &mut self.vehicles[at];
        v.dir = service.unwrap_or_else(|| if chance(4) < 0.5 { 1 } else { -1 });
        v.lane = if service.is_some() { lanes.len() - 1 } else { (chance(5) * lanes.len() as f64) as usize };
        v.road = road;
        v.along = i as f64 * ROAD_STEP;
        v.out = lanes[v.lane];
        // Some never get where they were going.
        let heavy = matches!(name, VehicleName::Lorry | VehicleName::Bus);
        v.broken = service.is_none() && (RoadKind::FourLane..=RoadKind::Hill).contains(&kind) && heavy && chance(6) < 0.05 && line.built[i] == Built::Open && line.lay[i] == 0.0;
        if v.broken {
            v.out = f64::from(line.paved[i]) - v.kind.width / 2.0 + 0.35;
        }
        v.temper = if self.varied_drivers { Temper::choose(name, chance(9)) } else { Temper::Regular };
        v.haste = 0.86 + chance(7) * 0.28;
        v.stretch = scene.crossings.stretch_at(road, v.along);
        (v.turn, v.halt, v.chosen) = (None, None, Chosen::Nothing);
        v.passing = false;
        (v.polite, v.quiet, v.flash, v.honks) = (0.0, 0.0, 0.0, 0);
        (v.veer, v.push) = (0.0, 0.0);
        v.mull = chance(8);
        v.state = [0.0; VEHICLE_STATE_SIZE];
        scene.note(v);
        let room = v.kind.length + 9.0 + if v.broken { 30.0 } else { 0.0 };
        let own = v.being;
        let meets = |o: &Being| (o.x - own.x).abs() < room + o.half_length && (o.z - own.z).abs() < room + o.half_length && (o.y - own.y).abs() < 6.0;
        // Everyone else as last seen, and the other vehicles as they are now.
        if scene.beings.iter().any(|o| o.user.is_none() && meets(o)) || self.vehicles.iter().any(|u| u.here && meets(&u.being)) {
            return false;
        }
        let v = &mut self.vehicles[at];
        if !v.broken {
            let speed = scene.free(v, line, i) * 0.92;
            v.set(f::V, speed);
        }
        v.here = true;
        v.enter(&mut sim.physics, Mode::Lane);
        if v.broken {
            v.set(f::WAIT, 1e6);
        }
        scene.note(v);
        (v.position, v.rotation) = scene.pose(v);
        v.jumps += 1;
        true
    }
}

/// What kind of vehicle a chance of 0 to 1 gives on a road at a real height.
fn pick(kind: RoadKind, real: f64, r: f64) -> VehicleName {
    let mix = &MIX[kind as usize];
    // Lorries and jeeps are most of what crosses the high passes.
    let share = |k: usize| mix[k] * if real > 3000.0 && matches!(NAMES[k], VehicleName::Car | VehicleName::Bus) { 0.5 } else { 1.0 };
    let mut left = r * (0..NAMES.len()).fold(0.0, |sum, k| sum + share(k));
    for (k, name) in NAMES.into_iter().enumerate() {
        left -= share(k);
        if left < 0.0 {
            return name;
        }
    }
    VehicleName::Jeep
}

fn retire(v: &mut RoadUser, physics: &mut Physics) {
    v.here = false;
    v.enter(physics, Mode::Lane);
    physics.body_mut(v.body).set_enabled(false);
    v.set(f::V, 0.0);
    v.position.y = -900.0;
    v.being.road = -1;
    v.turn = None;
    v.jumps += 1;
}

impl Scene {
    #[inline]
    fn net(&self) -> RoadNet<'_> {
        RoadNet::new(&self.land)
    }

    // --- Knowing what is where --------------------------------------------------------------------------------------

    /// Notes a truck. It counts as being on a road only when it is.
    fn admit(&self, p: &Vec3, l: &Vec3) -> Being {
        let mut g = Being { guest: true, x: p.x + self.origin.0, y: p.y, z: p.z + self.origin.1, vx: l.x, vz: l.z, half_length: 2.05, half_width: 0.95, ..Being::new(None) };
        let Some(on) = self.net().nearest(g.x, g.z, 22.0, Some(p.y)) else { return g };
        let line = &self.land.roads[on.road];
        let i = sample_at(line, on.s);
        if on.distance > f64::from(line.level[i]) + 0.5 {
            return g;
        }
        g.road = on.road as i32;
        g.s = on.s;
        g.aside = on.aside;
        g.speed = l.x * f64::from(line.hx[i]) + l.z * f64::from(line.hz[i]);
        g
    }

    fn note(&self, v: &mut RoadUser) {
        let mut own = v.being;
        own.half_length = v.kind.length / 2.0;
        own.half_width = v.kind.width / 2.0;
        own.road = v.road as i32;
        own.s = v.along;
        own.aside = v.way() * v.out;
        own.speed = v.speed() * v.way();
        own.fixed = v.broken;
        own.way = v.dir;
        if v.mode() == Mode::Loose {
            own.x = v.get(f::POSE) + self.origin.0;
            own.y = v.get(f::POSE + 1);
            own.z = v.get(f::POSE + 2) + self.origin.1;
            (own.vx, own.vz, own.speed) = (0.0, 0.0, 0.0);
            own.fixed = true;
            own.road = -1;
            if let Some(on) = self.net().nearest(own.x, own.z, 12.0, Some(own.y)) {
                (own.road, own.s, own.aside) = (on.road as i32, on.s, on.aside);
            }
            v.being = own;
            return;
        }
        if v.mode() == Mode::Return {
            own.speed = 0.0;
        }
        let at = self.locate(v, 0.0, 0.0);
        (own.x, own.y, own.z) = (at.x, at.y, at.z);
        own.vx = at.hx * v.speed();
        own.vz = at.hz * v.speed();
        v.being = own;
    }

    /// The place `offset` metres ahead of the middle of a vehicle, and which way it faces there.
    fn locate(&self, v: &RoadUser, offset: f64, more: f64) -> Spot {
        if let Some((turn, curve)) = v.turn.as_ref().and_then(|t| t.curve.as_ref().map(|c| (t, c))) {
            let g = turn.gone + offset;
            if g >= 0.0 && g <= curve.long {
                let at = curve.spot(g);
                let to = curve.long.min(g + 0.5);
                let (p, q) = (curve.spot(to - 0.5), curve.spot(to));
                let (dx, dz) = (q.x - p.x, q.z - p.z);
                let l = hypot(dx, dz);
                let l = if l == 0.0 { 1.0 } else { l };
                let (hx, hz) = (dx / l, dz / l);
                return Spot { x: at.x + hz * more, y: at.y, z: at.z - hx * more, hx, hz, bank: 0.0 };
            }
            let end = if g < 0.0 { &turn.a } else { &turn.b };
            let way = f64::from(end.way);
            let mut out = self.net().spot(end.road, end.s + way * if g < 0.0 { g } else { g - curve.long }, way * (end.out + more));
            out.hx *= way;
            out.hz *= way;
            return out;
        }
        let way = v.way();
        let mut out = self.net().spot(v.road, v.along + way * offset, way * (v.out + more));
        out.hx *= way;
        out.hz *= way;
        out
    }

    /// Metres of clear road ahead in the band around `out`, and what is at the end of it.
    fn look(&self, v: &RoadUser, out: f64, range: f64) -> Look {
        let mut best = Look { gap: range, other: None };
        let own = &v.being;
        let way = v.way();
        let half = v.kind.width / 2.0 + ELBOW;
        let turning = v.curve().is_some();
        // Which way it faces and how fast it goes only matter for those on other roads, who are few.
        let mut facing: Option<(f64, f64, f64)> = None;
        for (k, o) in self.beings.iter().enumerate() {
            let free = if o.road == own.road && !turning {
                let ahead = (o.s - own.s) * way;
                if ahead <= 0.0 || ahead > range + 12.0 || v.is(o) {
                    continue;
                }
                // Bikes squeeze past what others wait behind.
                if (o.aside * way - out).abs() > o.half_width + half {
                    continue;
                }
                ahead - o.half_length - own.half_length
            } else {
                // Other roads only matter where they meet this one.
                let (dx, dz) = (o.x - own.x, o.z - own.z);
                if dx.abs() > 24.0 || dz.abs() > 24.0 || (o.y - own.y).abs() > 3.0 || v.is(o) {
                    continue;
                }
                let (hx, hz, speed) = *facing.get_or_insert_with(|| {
                    let at = self.locate(v, 0.0, 0.0);
                    (at.hx, at.hz, hypot(own.vx, own.vz))
                });
                let ahead = dx * hx + dz * hz;
                let side = (dx * hz - dz * hx).abs();
                if ahead <= 0.0 || ahead > 9.0 + speed * 1.1 || side > o.half_width + half + 0.3 {
                    continue;
                }
                // Whoever comes the other way on another road is on his own side of it.
                if o.vx * hx + o.vz * hz < -1.0 {
                    continue;
                }
                ahead - o.half_length - own.half_length
            };
            if free < best.gap {
                best = Look { gap: free, other: Some(k) };
            }
        }
        best
    }

    /// Metres to whoever comes from behind in a band, and how fast they are.
    fn behind(&self, v: &RoadUser, out: f64) -> (f64, f64) {
        let (mut gap, mut speed) = (90.0, 0.0);
        let way = v.way();
        let own = v.being.half_length;
        for o in &self.beings {
            if o.road != v.road as i32 || v.is(o) || (o.aside * way - out).abs() > o.half_width + v.kind.width / 2.0 + ELBOW {
                continue;
            }
            let back = (v.along - o.s) * way;
            if back < -(own + o.half_length) || back - o.half_length - own > gap {
                continue;
            }
            gap = back - o.half_length - own;
            speed = o.speed * way;
        }
        (gap, speed)
    }

    /// Metres to the nearest one who comes toward it.
    fn oncoming(&self, v: &RoadUser, range: f64, long: f64) -> f64 {
        let way = v.way();
        let mut least = range;
        for o in &self.beings {
            if o.road != v.road as i32 || o.speed * way > -0.6 || o.half_length < long {
                continue;
            }
            let ahead = (o.s - v.along) * way;
            if ahead > 0.0 && ahead < least {
                least = ahead;
            }
        }
        least
    }

    /// Whether its driver can see that far along the road.
    fn sees(&self, v: &RoadUser, far: f64) -> bool {
        let line = &self.land.roads[v.road];
        let mut i = js_round(v.along / ROAD_STEP) as i64;
        let mut turned = 0.0;
        let mut d = 0.0;
        while d < far {
            if i < 1 || i > line.count as i64 - 2 {
                return false;
            }
            turned += f64::from(line.bend[i as usize]) * ROAD_STEP;
            if f64::abs(turned) > 0.75 {
                return false;
            }
            i += i64::from(v.dir);
            d += ROAD_STEP;
        }
        true
    }

    // --- Driving ----------------------------------------------------------------------------------------------------

    /// Fastest speed for 1 m/s² of sideways lean at each sample, already allowing for braking, in each direction.
    fn limit(&self, road: usize) -> &[f32] {
        self.limits[road].get_or_init(|| {
            let line = &self.land.roads[road];
            let n = line.count;
            let bend = |i: usize| f64::from(line.bend[i]).abs();
            let raw = |i: usize| (1.0 / bend(i).max(1e-4).max(bend(i.saturating_sub(1)) * 0.8).max(bend((i + 1).min(n - 1)) * 0.8)).sqrt().min(40.0);
            let mut out = vec![0.0_f32; n * 2].into_boxed_slice();
            let mut v = 40.0_f64;
            for i in (0..n).rev() {
                v = raw(i).min((v * v + EASE * ROAD_STEP).sqrt());
                out[i] = v as f32;
            }
            v = 40.0;
            for i in 0..n {
                v = raw(i).min((v * v + EASE * ROAD_STEP).sqrt());
                out[n + i] = v as f32;
            }
            out
        })
    }

    /// The speed that a driver would choose on an empty road.
    fn free(&self, v: &RoadUser, line: &RoadLine, i: usize) -> f64 {
        let pace = ROAD_SHAPES[line.kind[i] as usize].pace;
        let (a, b) = (i.saturating_sub(2), (i + 2).min(line.count - 1));
        let run = (b - a) as f64 * ROAD_STEP;
        let climb = ((line.y[b] - line.y[a]) / if run == 0.0 { 1.0 } else { run }) * v.way();
        let name = nth(v.name);
        let uphill = clamp(1.0 - climb.max(0.0) * LOADED[name], 0.42, 1.0);
        let downhill = clamp(1.0 + climb.min(0.0) * if LOADED[name] > 3.0 { 2.4 } else { 0.9 }, 0.6, 1.0);
        let bends = f64::from(self.limit(v.road)[if v.dir == 1 { 0 } else { line.count } + i]) * (v.kind.lean * self.grip).sqrt();
        let town = if self.land.settled(line.x[i], line.z[i]) > 0.25 { 0.72 } else { 1.0 };
        let urgency = v.temper.urgency(line.kind[i], self.grip);
        let boost = if town < 1. { 0.05 } else { 0.35 };
        let haste = v.haste + urgency * (1. + boost - v.haste);
        let target = pace * HASTE[name] * haste * uphill * downhill * town * (0.55 + 0.45 * self.grip);
        target.min(bends)
    }

    fn steer(&self, v: &mut RoadUser) {
        if v.broken {
            return;
        }
        let line = &self.land.roads[v.road];
        let i = sample_at(line, v.along);
        let shape = &ROAD_SHAPES[line.kind[i] as usize];
        let speed = v.speed();
        let name = nth(v.name);
        v.quiet += STEP_SECONDS;
        v.lane = v.lane.min(shape.lanes.len() - 1);
        if v.mull <= 0.0 {
            v.mull = 0.4 + hash2(self.tick, v.index as i32, 951) * 0.35;
            self.consider(v, line, i);
        }
        v.mull -= STEP_SECONDS;
        v.polite = (v.polite - STEP_SECONDS).max(0.0);

        let mut cruise = self.cruising(v, line, i);
        if v.passing {
            cruise = cruise.max((cruise * 1.3).min(30.0));
        }
        if v.polite > 0.0 {
            cruise *= 0.62;
        }
        if v.kind.length > 7.0 && line.kind[i] >= RoadKind::Hill {
            cruise = cruise.min(self.hairpin(v, line, i));
        }
        cruise = cruise.min(self.navigate(v));
        cruise = cruise.min(self.pull_in(v));

        // Where to be across the road.
        let wanted = v.halt.map_or_else(|| self.lane_place(v, line, i), |halt| halt.out);
        if v.curve().is_none() {
            let across = clamp((wanted - v.out) * 0.9, -1.35, 1.35);
            let angle = clamp(across / speed.max(2.2), -SHARPEST, SHARPEST);
            // Nobody dawdles on the wrong side. A bend leaves less for anything else.
            let hurry = shape.median == 0.0 && lanes_differ(shape.lanes) && (v.passing || v.out < 0.0);
            let bend = speed * speed * f64::from(line.bend[i]).abs();
            let force = if hurry { BRISK.min((4.6 - bend).max(1.0)) } else { GENTLE.min((4.0 - bend).max(0.7)) } * (0.4 + 0.6 * self.grip);
            v.bear(angle, speed, force);
            v.out += v.get(f::DRIFT) * speed * STEP_SECONDS;
        } else {
            v.bear(0.0, speed, GENTLE);
        }

        let Look { mut gap, mut other } = self.look(v, v.out, SIGHT);
        if (wanted - v.out).abs() > 0.9 {
            let there = self.look(v, wanted, SIGHT);
            if there.gap < gap {
                Look { gap, other } = there;
            }
        }
        let other = other.map(|k| &self.beings[k]);

        // Intelligent driver model: hurry toward the cruising speed, and hold back by how fast the gap closes.
        // Quicker launch, unchanged braking and emergency gap calculation.
        let urgency = v.temper.urgency(line.kind[i], self.grip);
        let pull = v.kind.pull;
        let launch = pull * (1. + 0.32 * urgency);
        let ratio = speed / cruise.max(0.5);
        let mut a = if speed > cruise { (-BRAKE * 1.4).max((cruise - speed) * 2.2) } else { launch * (1.0 - ratio * ratio * ratio * ratio) };
        if let Some(o) = other {
            let lead = if o.road == v.road as i32 {
                o.speed * v.way()
            } else {
                let at = self.locate(v, 0.0, 0.0);
                o.vx * at.hx + o.vz * at.hz
            };
            let standing = lead.abs() < 0.6;
            let stop = if standing && o.fixed { (5.5 + v.kind.length * 0.35).max(swing(v, o)) } else { 2.1 };
            let slow = lead.max(-4.0);
            let room = if v.passing { 1.6 } else { stop } + (speed * HEADWAY[name] * if v.passing { 0.4 } else { 1.0 } + (speed * (speed - slow)) / (2.0 * (pull * BRAKE).sqrt())).max(0.0);
            let squeeze = room / gap.max(0.3);
            a -= launch * squeeze * squeeze;
            // Somebody comes the wrong way.
            if lead < -2.0 && gap < 60.0 {
                warn(v, 1.2);
            }
        }
        a = clamp(a, -HARDEST * (0.35 + 0.65 * self.grip), launch);
        // Feet take a moment as well, unless it is a matter of touching.
        v.push += clamp(a - v.push, -if gap < 3.0 { 4.0 * STAMP } else { STAMP } * STEP_SECONDS, EASY * STEP_SECONDS * if v.push < 0.0 { 2.5 } else { 1.0 });
        let a = if speed > 0.0 || v.push > 0.0 { v.push } else { 0.0 };
        v.acceleration += (a - v.acceleration) * 0.2;
        // Bumper to bumper it stops at once, but not in no time.
        v.set(f::V, if gap < 0.5 && other.is_some() { (speed - 0.25).min(2.0 + gap.max(0.0) * 6.0).max(0.0) } else { (speed + a * STEP_SECONDS).max(0.0) });

        let wait = v.get(f::WAIT);
        if let (true, Some(o), None) = (gap < 10.0 && speed < 1.0, other, &v.halt) {
            v.set(f::WAIT, wait + STEP_SECONDS);
            if v.get(f::WAIT) > 2.5 && o.user.is_none() {
                let patience = 3.5 + hash2(v.index as i32, self.tick, 952) * 5.0;
                warn(v, patience);
            }
        } else if gap > 14.0 || speed > 2.5 {
            v.set(f::WAIT, (wait - STEP_SECONDS * 2.0).max(0.0));
        }

        if self.caught(v, gap, if shape.median > 0.0 { 0.0 } else { shape.lanes[0] }) {
            return;
        }
        let step = v.speed() * STEP_SECONDS;
        self.advance(v, step);
    }

    /// Someone who is stuck on the wrong side rolls back until there is room in the right lane.
    fn caught(&self, v: &mut RoadUser, gap: f64, lane: f64) -> bool {
        // Whoever still moves is on his way past.
        if v.out > 0.3 || lane == 0.0 || v.curve().is_some() || v.waiting() < 2.5 || gap > 6.0 || v.speed() > 0.2 {
            return false;
        }
        if self.behind(v, v.out).0 < 1.5 {
            return false;
        }
        v.passing = false;
        let free = self.behind(v, lane).0 > 1.5 && self.look(v, lane, 12.0).gap > 3.0;
        // Backwards, with the tail toward its own side when that is free.
        v.bear(if free { -SHARPEST } else { 0.0 }, -1.1, GENTLE);
        v.out -= v.get(f::DRIFT) * 1.1 * STEP_SECONDS;
        v.set(f::V, 0.0);
        v.push = 0.0;
        v.along -= v.way() * 1.1 * STEP_SECONDS;
        true
    }

    /// Two long vehicles cannot meet inside a hairpin. Whoever drives downhill waits before it.
    fn hairpin(&self, v: &RoadUser, line: &RoadLine, i: usize) -> f64 {
        let tight = |by: i32| f64::from(line.bend[shifted(line, i, by)]).abs() > 0.055;
        if tight(0) {
            return f64::INFINITY;
        }
        let Some(k) = (1..7).find(|k| tight(k * v.dir)) else { return f64::INFINITY };
        let far = f64::from(k) * ROAD_STEP;
        let down = line.y[shifted(line, i, 8 * v.dir)] < line.y[i];
        if self.oncoming(v, 46.0 + far, 3.0) > if down { 40.0 } else { 22.0 } + far {
            return f64::INFINITY;
        }
        (2.0 * 1.3 * (far - v.being.half_length - 5.0).max(0.0)).sqrt()
    }

    /// The free speed here, also on the way round a corner.
    fn cruising(&self, v: &RoadUser, line: &RoadLine, i: usize) -> f64 {
        match &v.turn {
            Some(turn) if turn.curve.is_some() => {
                if turn.to.through {
                    20.0
                } else {
                    turn.pace
                }
            }
            _ => self.free(v, line, i),
        }
    }

    fn lane_place(&self, v: &RoadUser, line: &RoadLine, i: usize) -> f64 {
        let shape = &ROAD_SHAPES[line.kind[i] as usize];
        let way = v.way();
        let edge = f64::from(line.paved[i]) - v.kind.width / 2.0;
        if shape.lanes[0] == 0.0 {
            // A track is a single lane. People meet by leaning toward their own edge.
            return if self.oncoming(v, 38.0, 0.0) < 38.0 || v.polite > 0.0 || self.crowded(v) { (edge + 0.6).max(0.9) } else { 0.0 };
        }
        if v.passing {
            return -shape.lanes[0].min(edge.max(0.4));
        }
        let mut own = shape.lanes[v.lane];
        if shape.median == 0.0 {
            // Give a little room to anyone who strays toward the middle, or who asks for it.
            if v.polite > 0.0 {
                return own.max(edge + 0.45);
            }
            for g in &self.guests {
                // Something that is parked is driven round, on the other side.
                if g.road != v.road as i32 || g.fixed {
                    continue;
                }
                let ahead = (g.s - v.along) * way;
                if ahead > -4.0 && ahead < 30.0 && g.speed * way < 2.0 && (g.aside * way).abs() < v.kind.width / 2.0 + 1.1 {
                    own = own.max(edge + 0.3);
                }
            }
        }
        own
    }

    fn crowded(&self, v: &RoadUser) -> bool {
        self.guests.iter().any(|g| g.road == v.road as i32 && (g.s - v.along).abs() < 26.0 && (g.s - v.along) * v.way() > -14.0)
    }

    /// How much a driver would gain in a lane of a divided road. Below zero where something slows him.
    fn force(&self, v: &RoadUser, lanes: &[f64], k: usize, want: f64) -> f64 {
        let Look { gap, other } = self.look(v, lanes[k], SIGHT);
        let lead = other.map_or(want, |o| self.beings[o].speed * v.way());
        let speed = v.speed();
        let reach = 3.0 + speed * HEADWAY[nth(v.name)] + ((speed * (speed - lead)) / (2.0 * (v.kind.pull * BRAKE).sqrt())).max(0.0);
        // Traffic that is as fast as this driver wants to go is no reason to move.
        let squeeze = reach / gap.max(0.5);
        let held = if lead >= want && gap > reach { 0.0 } else { -(squeeze * squeeze) - (want - lead).max(0.0) * clamp(1.4 - gap / 90.0, 0.0, 1.0) * 0.25 };
        held + if v.leaves() { (k as f64 - lanes.len() as f64) * 2.0 } else { 0.0 }
    }

    /// Thinks about changing lanes, or about getting past whoever is in front.
    fn consider(&self, v: &mut RoadUser, line: &RoadLine, i: usize) {
        if v.curve().is_some() || v.halt.is_some() {
            return;
        }
        let shape = &ROAD_SHAPES[line.kind[i] as usize];
        let lanes = shape.lanes;
        let want = self.free(v, line, i);
        if self.stops_here(v, line) {
            return;
        }
        let way = v.way();
        if shape.median > 0.0 {
            let here = self.force(v, lanes, v.lane, want);
            let mut best = v.lane;
            let mut gain = 0.55 - 0.2 * v.temper.urgency(line.kind[i], self.grip);
            for k in [v.lane as i32 + 1, v.lane as i32 - 1] {
                if k < 0 || k as usize >= lanes.len() {
                    continue;
                }
                let k = k as usize;
                let better = self.force(v, lanes, k, want) - here + if k > v.lane { 0.35 } else { -0.05 };
                if better < gain {
                    continue;
                }
                let (back, speed) = self.behind(v, lanes[k]);
                if back < 3.0 + (speed - v.speed()).max(0.0) * 2.4 || self.look(v, lanes[k], 40.0).gap < 5.0 + (v.speed() * 0.3).max(0.0) {
                    continue;
                }
                (best, gain) = (k, better);
            }
            v.lane = best;
            return;
        }
        // Horn before a blind bend, as the signs ask.
        if v.speed() > 3.0 && turning(line, i, 2 * v.dir, 9 * v.dir).abs() > 1.15 && turning(line, i, -6 * v.dir, 0).abs() < 0.7 && hash2(i as i32 >> 3, v.index as i32, 955) < 0.42 {
            warn(v, 8.0);
        }
        if lanes[0] == 0.0 {
            return;
        }
        let own = lanes[0];
        let ahead = self.look(v, own, 60.0);
        let road = v.road as i32;
        let (long, wide) = (v.being.half_length, v.kind.width / 2.0);
        if v.passing {
            let beside = ahead.other.is_some() && ahead.gap < 7.0;
            let level = self.beings.iter().any(|o| o.road == road && !v.is(o) && (o.aside * way - own).abs() < o.half_width + wide && (o.s - v.along).abs() < o.half_length + long + 2.5);
            // Back into the lane when it is past, or when somebody comes and there is still room to pull in.
            if (!beside && !level) || (!level && v.out > 0.2 && self.oncoming(v, 120.0, 0.0) < 20.0 + v.speed() * 3.0) {
                v.passing = false;
                v.mull = 2.5;
            }
            return;
        }
        let Some(front) = ahead.other else { return };
        let other = &self.beings[front];
        if v.polite > 0.0 || v.leaves() {
            return;
        }
        let slow = other.speed * way;
        if slow < -0.6 {
            return;
        }
        let standing = slow < 0.6;
        let urge = v.temper.urgency(line.kind[i], self.grip);
        let patient = if standing { ahead.gap > 15.0 || v.waiting() < if other.fixed { 0.8 } else { 3.2 } } else { ahead.gap > 24.0 + 4. * urge || slow > want * (0.74 + 0.12 * urge) || want - slow < 1.8 };
        if patient {
            return;
        }
        let pace = if standing { 4.5 } else { v.speed().max(slow + 4.0) };
        let seconds = (ahead.gap + other.half_length * 2.0 + v.kind.length + 7.0) / (pace - slow).max(1.8) + 1.0;
        let far = pace * seconds;
        if !self.sees(v, far.min(if standing { 30.0 } else { 400.0 })) && v.waiting() < 14.0 {
            return;
        }
        if self.oncoming(v, far + 15.0 * seconds, 0.0) < far + 13.0 * seconds {
            return;
        }
        if self.look(v, -own, far).gap < far - 2.0 || self.behind(v, -own).0 < 6.0 {
            return;
        }
        // There must be room to pull in again beyond it.
        let beyond = (other.s - v.along) * way + other.half_length;
        let half = v.kind.length / 2.0;
        let taken = |(k, o): (usize, &Being)| {
            k != front && o.road == road && !v.is(o) && (o.aside * way - own).abs() < o.half_width + wide && ((o.s - v.along) * way - o.half_length - beyond - half - 4.0).abs() < half + 6.0 + o.half_length
        };
        if self.beings.iter().enumerate().any(taken) {
            return;
        }
        // Nobody overtakes just before a junction.
        if (self.crossings.end(v.stretch, v.dir) - v.along) * way < far + 12.0 {
            return;
        }
        v.passing = true;
        // What it waited behind no longer counts, or it would give up at once.
        v.set(f::WAIT, 0.0);
        warn(v, 6.0);
    }

    /// Buses call at shelters, and anyone may fancy a cup of tea.
    fn stops_here(&self, v: &mut RoadUser, line: &RoadLine) -> bool {
        if v.leaves() {
            return false;
        }
        let way = v.way();
        for lay in &line.lays {
            let s = lay.mid as f64 * ROAD_STEP;
            let ahead = (s - v.along) * way;
            if !(30.0..=62.0).contains(&ahead) || lay.side != v.dir {
                continue;
            }
            let bus = v.name == VehicleName::Bus;
            let chance = match lay.use_ {
                LayUse::Shelter if bus => 0.95,
                LayUse::Dhaba | LayUse::Stall => {
                    if bus {
                        0.3
                    } else {
                        0.08
                    }
                }
                _ => 0.0,
            };
            if hash2(v.index as i32 + v.honks as i32 * 64, lay.seed, 953) > chance {
                continue;
            }
            // Someone is there already.
            let paved = f64::from(line.paved[lay.mid]);
            if self.beings.iter().any(|o| o.road == v.road as i32 && (o.s - s).abs() < 12.0 && o.aside * way > paved - 0.6) {
                continue;
            }
            v.halt = Some(Halt { s, out: paved + v.kind.width / 2.0 + 0.15, seconds: 6.0 + hash2(v.index as i32, lay.seed, 954) * 9.0, arrived: false });
            return true;
        }
        false
    }

    /// Speed that brings it to a stop where it means to.
    fn pull_in(&self, v: &mut RoadUser) -> f64 {
        let Some(mut halt) = v.halt else { return f64::INFINITY };
        let left = (halt.s - v.along) * v.way();
        if left < -14.0 {
            v.halt = None;
            return f64::INFINITY;
        }
        if halt.arrived {
            halt.seconds -= STEP_SECONDS;
            v.halt = Some(halt);
            if halt.seconds > 0.0 {
                return 0.0;
            }
            // Out again when nobody is coming from behind.
            let line = &self.land.roads[v.road];
            let (gap, speed) = self.behind(v, ROAD_SHAPES[line.kind[sample_at(line, v.along)] as usize].lanes[v.lane]);
            if gap < 8.0 + speed * 2.5 {
                return 0.0;
            }
            v.halt = None;
            return f64::INFINITY;
        }
        if left < 1.2 && v.speed() < 0.6 {
            halt.arrived = true;
            v.halt = Some(halt);
        }
        (2.0 * 0.9 * left.max(0.0)).sqrt().max(if left > 0.4 { 0.5 } else { 0.0 })
    }

    /// Chooses the way on at the next junction, and how fast it can be approached.
    fn navigate(&self, v: &mut RoadUser) -> f64 {
        if let Some(turn) = v.turn {
            if turn.curve.is_some() {
                return f64::INFINITY;
            }
            let left = (turn.a.s - v.along) * v.way();
            let nose = left - v.being.half_length - 0.8;
            let mut begun = false;
            if nose <= 1.4 && (!turn.to.yields || ((self.tick + v.index as i32) % 8 == 0 && self.clear(v, &turn))) {
                self.begin(v);
                begun = true;
            }
            let slow = turn.pace;
            // The start of a turn that has begun is where the nose is now.
            let roll = (slow * slow + 2.0 * 1.2 * left.max(0.0)).sqrt();
            if !turn.to.yields || begun {
                return roll;
            }
            // It rolls up to the edge, and looks.
            return roll.min(if nose < 0.3 { 0.0 } else { (2.0 * 1.3 * nose).sqrt() + 0.4 });
        }
        let end = self.crossings.end(v.stretch, v.dir);
        let left = (end - v.along) * v.way();
        if left > 175.0 {
            return f64::INFINITY;
        }
        if v.chosen == Chosen::Nothing {
            self.choose(v);
        }
        match v.chosen {
            Chosen::End if left < 9.0 => 0.0,
            Chosen::End => (2.0 * 1.1 * (left - 8.5)).sqrt(),
            Chosen::Way(c) => {
                if c.through && left <= 0.0 {
                    v.stretch = c.stretch;
                    v.chosen = Chosen::Nothing;
                }
                f64::INFINITY
            }
            Chosen::Nothing => f64::INFINITY,
        }
    }

    fn choose(&self, v: &mut RoadUser) {
        let roads = &self.land.roads;
        let stretches = self.net().stretches();
        let ways = self.crossings.from(v.stretch, v.dir);
        let name = nth(v.name);
        let kind_at = |road: usize, s: f64| roads[road].kind[sample_at(&roads[road], s)] as usize;
        let weight = |c: &Crossing| {
            let kind = kind_at(stretches[c.stretch].road, c.join);
            if MIX[kind][name] == 0.0 || (c.leave - v.along) * v.way() < if c.through { 0.0 } else { 26.0 } {
                return 0.0;
            }
            DENSITY[kind] * if c.through { 4.0 } else { 1.0 }
        };
        let total = ways.iter().fold(0.0, |sum, c| sum + weight(c));
        let mut r = hash2(v.index as i32, v.stretch as i32 + self.tick, 955) * total;
        for c in ways {
            let w = weight(c);
            if w == 0.0 {
                continue;
            }
            r -= w;
            if r >= 0.0 {
                continue;
            }
            v.chosen = Chosen::Way(*c);
            if c.through {
                return;
            }
            let road = stretches[c.stretch].road;
            let lanes = ROAD_SHAPES[kind_at(road, c.join)].lanes;
            let (a, b) = (TurnEnd { road: v.road, way: v.dir, s: c.leave, out: v.out }, TurnEnd { road, way: c.way, s: c.join, out: lanes[lanes.len() - 1] });
            v.turn = Some(self.paced(v, Turn { to: *c, road, curve: None, gone: 0.0, a, b, entered: false, pace: 0.0 }));
            return;
        }
        // Carriageways that end are joined by a bend around the end of the median.
        let end = self.crossings.end(v.stretch, v.dir);
        let shape = &ROAD_SHAPES[kind_at(v.road, end)];
        if ways.is_empty() && shape.median > 0.0 {
            let s = end - v.way() * 13.0;
            let to = Crossing { stretch: v.stretch, way: -v.dir, through: false, leave: s, join: s, angle: -std::f64::consts::PI, yields: false };
            let out = shape.lanes[v.lane.min(shape.lanes.len() - 1)];
            v.chosen = Chosen::Way(to);
            let (a, b) = (TurnEnd { road: v.road, way: v.dir, s, out }, TurnEnd { road: v.road, way: to.way, s, out });
            v.turn = Some(self.paced(v, Turn { to, road: v.road, curve: None, gone: 0.0, a, b, entered: false, pace: 0.0 }));
            return;
        }
        v.chosen = Chosen::End;
    }

    /// Lays the curve through a junction from where the vehicle is now.
    fn begin(&self, v: &mut RoadUser) {
        let nose = v.being.half_length + 0.4;
        let (s, out) = (v.along + v.way() * nose, v.out);
        if let Some(mut turn) = v.turn {
            turn.a.s = s;
            turn.a.out = out;
            turn = self.paced(v, turn);
            turn.curve = Some(self.curve(&turn));
            turn.gone = -nose;
            v.turn = Some(turn);
        }
    }

    /// Works out how fast somebody would take a turn.
    fn paced(&self, v: &RoadUser, mut turn: Turn) -> Turn {
        let heavy = matches!(v.name, VehicleName::Bus | VehicleName::Lorry);
        turn.pace = clamp((CORNER * self.grip * if heavy { 0.7 } else { 1.0 } / self.curve(&turn).tight.max(0.01)).sqrt(), 2.2, 9.0);
        turn
    }

    fn curve(&self, Turn { a, b, .. }: &Turn) -> Curve {
        let net = self.net();
        let from = net.spot(a.road, a.s, f64::from(a.way) * a.out);
        let to = net.spot(b.road, b.s, f64::from(b.way) * b.out);
        Curve::new(&from, a.way, &to, b.way)
    }

    /// Whether the way through a junction is free, and nobody is about to come through it.
    fn clear(&self, v: &mut RoadUser, turn: &Turn) -> bool {
        let curve = self.curve(turn);
        let middle = curve.spot(curve.long * 0.6);
        let wait = v.get(f::WAIT) + STEP_SECONDS * 8.0;
        v.set(f::WAIT, wait);
        let patient = v.waiting() < 9.0;
        for o in &self.beings {
            if v.is(o) || (o.y - middle.y).abs() > 4.0 {
                continue;
            }
            let (dx, dz) = (middle.x - o.x, middle.z - o.z);
            let d = hypot(dx, dz);
            if d > 95.0 {
                continue;
            }
            // Whoever queues behind has to wait as well.
            if o.road == v.road as i32 && o.user.is_some() && o.way == v.dir && (v.along - o.s) * v.way() > 0.0 {
                continue;
            }
            let pace = hypot(o.vx, o.vz);
            if d < curve.long + 8.0 {
                // Someone who waits too is only in the way when he stands on the very spot.
                let room = o.half_width + v.being.half_width + if pace > 0.6 { o.half_length } else { 0.25 };
                let mut g = 1.0;
                while g < curve.long {
                    let p = curve.spot(g);
                    if hypot(p.x - o.x, p.z - o.z) < room {
                        return false;
                    }
                    g += 1.5;
                }
            }
            if pace < 1.0 || (o.vx * dx + o.vz * dz) / (pace * if d == 0.0 { 1.0 } else { d }) < 0.8 {
                continue;
            }
            if (d - o.half_length - 4.0) / pace < if patient { 4.0 } else { 2.0 } {
                return false;
            }
        }
        true
    }

    /// Moves a vehicle on by a distance.
    fn advance(&self, v: &mut RoadUser, step: f64) {
        let Some((mut turn, long)) = v.turn.and_then(|t| t.curve.as_ref().map(|c| c.long).map(|long| (t, long))) else {
            // Both axles stay on the road where it ends.
            let half = v.kind.wheelbase / 2.0 + 0.5;
            let whole = (self.land.roads[v.road].count - 1) as f64 * ROAD_STEP;
            let on = v.along + v.way() * step;
            v.along = clamp(on, half.min(v.along), (whole - half).max(v.along.min(whole)));
            if v.along != on {
                v.set(f::V, 0.0);
            }
            return;
        };
        turn.gone += step;
        if !turn.entered {
            v.along = turn.a.s + v.way() * turn.gone.min(0.0);
            if turn.gone > long / 2.0 {
                turn.entered = true;
                v.road = turn.b.road;
                v.dir = turn.b.way;
                v.out = turn.b.out;
                let line = &self.land.roads[v.road];
                let lanes = ROAD_SHAPES[line.kind[sample_at(line, turn.b.s)] as usize].lanes;
                v.lane = lanes.iter().position(|&l| l == turn.b.out).unwrap_or(0);
                v.passing = false;
            }
        }
        if turn.entered {
            v.along = clamp(turn.b.s + v.way() * (turn.gone - long), 0.0, (self.land.roads[v.road].count - 1) as f64 * ROAD_STEP);
        }
        if turn.gone < long + v.being.half_length + 1.0 {
            v.turn = Some(turn);
            return;
        }
        v.turn = None;
        v.chosen = Chosen::Nothing;
        v.stretch = self.crossings.stretch_at(v.road, v.along);
    }

    // --- Bodies -----------------------------------------------------------------------------------------------------

    /// Where a vehicle stands in the window.
    fn pose(&self, v: &RoadUser) -> (Vec3, Quat) {
        let k = f::POSE;
        let place = Vec3::new(v.get(k), v.get(k + 1), v.get(k + 2));
        let turn = Quat::new(v.get(k + 3), v.get(k + 4), v.get(k + 5), v.get(k + 6));
        if v.mode() == Mode::Loose {
            return (place, turn);
        }
        // Both axles follow the lane, so long vehicles swing through a bend as they should.
        let half = v.kind.wheelbase / 2.0;
        let swing = v.get(f::DRIFT) * half;
        let (front, rear) = (self.locate(v, half, swing), self.locate(v, -half, -swing));
        let (dx, dy, dz) = (front.x - rear.x, front.y - rear.y, front.z - rear.z);
        let mut position = Vec3::new((front.x + rear.x) / 2.0 - self.origin.0, (front.y + rear.y) / 2.0, (front.z + rear.z) / 2.0 - self.origin.1);
        let yaw = dx.atan2(dz);
        let pitch = -dy.atan2(hypot(dx, dz));
        let roll = if v.curve().is_some() { 0.0 } else { front.bank * v.way() };
        let level = multiply_quat(Quat::new(0.0, (yaw / 2.0).sin(), 0.0, (yaw / 2.0).cos()), Quat::new((pitch / 2.0).sin(), 0.0, 0.0, (pitch / 2.0).cos()));
        let mut rotation = multiply_quat(level, Quat::new(0.0, 0.0, (roll / 2.0).sin(), (roll / 2.0).cos()));
        if v.mode() != Mode::Return {
            return (position, rotation);
        }
        let t = clamp(v.get(f::TIMER) / RETURN_SECONDS, 0.0, 1.0);
        let k = 1.0 - t * t * (3.0 - 2.0 * t);
        position.x += (place.x - position.x) * k;
        position.y += (place.y - position.y) * k;
        position.z += (place.z - position.z) * k;
        lean(&mut rotation, turn, k);
        (position, rotation)
    }

    fn present(&self, v: &mut RoadUser, near: &[Vec3], physics: &mut Physics) {
        if v.mode() == Mode::Loose {
            // Left far behind, a wreck stays as it is. The ground under it may no longer exist.
            let close = near.iter().any(|p| (p.x - v.position.x).abs() < 100.0 && (p.z - v.position.z).abs() < 100.0);
            let enabled = physics.body(v.body).is_enabled();
            if close && !enabled {
                v.write(physics);
            } else if !close && enabled {
                physics.body_mut(v.body).set_enabled(false);
            }
            return;
        }
        let (before, turned) = (v.position, v.rotation);
        (v.position, v.rotation) = self.pose(v);
        let at = v.position;
        let close = near.iter().any(|p| (p.x - at.x).abs() < REACH && (p.z - at.z).abs() < REACH && (p.y - at.y).abs() < 20.0);
        v.carry(physics, before, turned, close);
    }

    /// Drives on after a collision, once it stands on the road and nobody is close.
    fn recover(&self, v: &mut RoadUser, near: &[Vec3], physics: &mut Physics) {
        let k = f::POSE;
        let (lx, ly, lz) = (v.get(k + 7), v.get(k + 8), v.get(k + 9));
        if (lx * lx + ly * ly + lz * lz).sqrt() > 0.4 && physics.body(v.body).is_enabled() {
            let timer = v.get(f::TIMER).min(1.0);
            v.set(f::TIMER, timer);
        }
        if v.get(f::TIMER) < 5.0 {
            return;
        }
        let (qx, qy, qz, qw) = (v.get(k + 3), v.get(k + 4), v.get(k + 5), v.get(k + 6));
        let upright = 1.0 - 2.0 * (qx * qx + qz * qz) > 0.86;
        let (x, z) = (v.get(k), v.get(k + 2));
        let closest = near.iter().fold(f64::INFINITY, |least, p| least.min(hypot(p.x - x, p.z - z)));
        let own = v.being;
        if !upright || own.road < 0 || closest < v.kind.length / 2.0 + 4.0 {
            return;
        }
        let line = &self.land.roads[own.road as usize];
        let lanes = ROAD_SHAPES[line.kind[sample_at(line, own.s)] as usize].lanes;
        // It goes on in whichever direction it faces.
        let (fx, fz) = (2.0 * (qx * qz + qw * qy), 1.0 - 2.0 * (qx * qx + qy * qy));
        let at = self.net().spot(own.road as usize, own.s, 0.0);
        v.dir = if fx * at.hx + fz * at.hz >= 0.0 { 1 } else { -1 };
        v.road = own.road as usize;
        v.along = own.s;
        v.lane = lanes.len() - 1;
        // From where it stands and the way it points, so that it steers back into its lane by itself.
        let edge = (f64::from(line.paved[sample_at(line, own.s)]) - 0.3).max(0.5);
        v.out = clamp(own.aside * v.way(), -edge, edge);
        let (hx, hz) = (at.hx * v.way(), at.hz * v.way());
        let askew = clamp((fx * hz - fz * hx).atan2(fx * hx + fz * hz), -SHARPEST, SHARPEST);
        if self.beings.iter().any(|o| o.road == own.road && !v.is(o) && (o.aside * v.way() - v.out).abs() < 2.0 && (o.s - v.along).abs() < o.half_length + own.half_length + 2.0) {
            return;
        }
        v.stretch = self.crossings.stretch_at(v.road, v.along);
        (v.turn, v.halt, v.chosen) = (None, None, Chosen::Nothing);
        v.passing = false;
        v.set(f::V, 0.0);
        v.set(f::DRIFT, askew);
        (v.veer, v.push) = (0.0, 0.0);
        v.enter(physics, Mode::Return);
    }
}

/// Whether a road has a lane for each way.
fn lanes_differ(lanes: &[f64]) -> bool {
    lanes[0] != 0.0
}

/// Metres of free road that a driver needs to swing out round something that stands in his way.
fn swing(v: &RoadUser, other: &Being) -> f64 {
    if other.road != v.road as i32 {
        return 0.0;
    }
    (v.out - other.aside * v.way() + other.half_width + v.kind.width / 2.0 + ELBOW).max(0.0) / SHARPEST + 3.0 + v.kind.wheelbase * SHARPEST / CIRCLE
}

/// Sounds the horn, unless it has just done so.
fn warn(v: &mut RoadUser, patience: f64) {
    if v.quiet < patience {
        return;
    }
    v.quiet = 0.0;
    v.honks += 1;
    v.flash = 0.9;
}

/// How far a road turns between two places near a sample, in radians.
fn turning(line: &RoadLine, i: usize, a: i32, b: i32) -> f64 {
    let (p, q) = (i as i64 + i64::from(a.min(b)), i as i64 + i64::from(a.max(b)));
    (p.max(0)..=q.min(line.count as i64 - 1)).fold(0.0, |sum, k| sum + f64::from(line.bend[k as usize]) * ROAD_STEP)
}

#[test]
fn hurried_drivers_are_rare_and_back_off_on_bad_surfaces() {
    let count = |name| (0..1000).filter(|&i| Temper::choose(name, i as f64 / 1000.) == Temper::Impatient).count();
    assert_eq!(count(VehicleName::Car), 40);
    assert_eq!(count(VehicleName::Bus) + count(VehicleName::Lorry), 0);
    let fast = Temper::Impatient;
    assert!(fast.urgency(RoadKind::Highway, 1.) > Temper::Brisk.urgency(RoadKind::Highway, 1.));
    assert_eq!(fast.urgency(RoadKind::Track, 1.), 0.);
    assert_eq!(fast.urgency(RoadKind::Highway, 0.65), 0.);
}
