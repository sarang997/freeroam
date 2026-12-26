//! Rocks that come down on the hill roads.
use std::sync::{Arc, OnceLock};

use rapier3d::prelude::{ColliderBuilder, Point, RigidBodyBuilder, RigidBodyHandle};
use world::{hash2, js_round, smoothstep, Built, Land, Quat, RoadKind, RoadLine, RoadNet, Vec3, ROAD_STEP};

use super::happenings::{HappeningKind, Happenings};
use super::road_traffic::{Being, RoadTraffic};
use super::roaming::WINDOW;
use super::weather::JourneyWeather;
use crate::clock::STEP_SECONDS;
use crate::ground::{group, groups, GroundQuery};
use crate::math::{clamp, length};
use crate::physics::{from_rotation, from_vector, to_rotation, to_vector};
use crate::world::SimWorld;

/// How many rocks can come down at once.
pub const ROCKS: usize = 14;
/// Metres from the middle of each rock to its farthest corner.
pub const ROCK_SIZES: [f64; ROCKS] = [0.55, 0.48, 0.42, 0.37, 0.33, 0.3, 0.27, 0.24, 0.21, 0.19, 0.17, 0.155, 0.14, 0.13];
/// Flat sides of a rock.
const SIDES: usize = 11;
/// Rocks smaller than this are no reason for a driver to stop.
const NOTICED: f64 = 0.18;
/// Seconds between the first stones and the first rock, and until the last one has come down.
const WARNING: f64 = 1.3;
const COMING: f64 = 4.2;
/// Seconds for which rocks that lie in the free lane still roll on, and after which whatever is left there is gone.
const RESTLESS: f64 = 13.0;
const STUCK: f64 = 19.0;
/// Seconds after which the road has been cleared, and metres that the truck may be away from it.
const CLEARED: f64 = 180.0;
const PAST: f64 = 250.0;
/// Metres ahead of the truck at which a rockfall may begin.
const NEAR: f64 = 45.0;
const FAR: f64 = 140.0;
/// Metres past the middle of the road that no rock may reach from the side of the hill.
const FREE: f64 = -0.36;
const GRAVITY: f64 = 9.81;
/// How far each point of a spiral on a ball is turned from the one before.
const SPIRAL: f64 = 2.39996;

#[inline]
fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

/// Unit normals and distances of the sides of each rock.
fn cuts() -> &'static [[[f64; 4]; SIDES]; ROCKS] {
    static CUTS: OnceLock<[[[f64; 4]; SIDES]; ROCKS]> = OnceLock::new();
    CUTS.get_or_init(|| {
        std::array::from_fn(|rock| {
            std::array::from_fn(|k| {
                // Spread evenly over a ball, and then pushed about.
                let r = |seed: i32| hash2(rock as i32, k as i32, seed);
                let y = clamp(1.0 - (2.0 * (k as f64 + 0.5)) / SIDES as f64 + (r(701) - 0.5) * 0.3, -1.0, 1.0);
                let a = k as f64 * SPIRAL + r(702) * 0.9;
                let flat = (1.0 - y * y).sqrt();
                [a.sin() * flat, y, a.cos() * flat, 0.56 + r(703) * 0.3]
            })
        })
    })
}

/// How far the surface of a rock is from its middle in a direction, as a share of its size: a ball with its sides knocked flat.
pub fn rock_reach(rock: usize, x: f64, y: f64, z: f64) -> f64 {
    let mut reach = 1.0_f64;
    for [nx, ny, nz, d] in cuts()[rock] {
        let toward = nx * x + ny * y + nz * z;
        if toward > 0.01 {
            reach = reach.min(d / toward);
        }
    }
    reach
}

fn hull(rock: usize, size: f64) -> ColliderBuilder {
    let n = if size > 0.25 { 40 } else { 24 };
    let points: Vec<Point<f32>> = (0..n)
        .map(|k| {
            let k = f64::from(k);
            let y = 1.0 - (2.0 * (k + 0.5)) / f64::from(n);
            let r = (1.0 - y * y).sqrt();
            let (x, z) = ((k * SPIRAL).sin() * r, (k * SPIRAL).cos() * r);
            let reach = rock_reach(rock, x, y, z) * size;
            Point::new((x * reach) as f32, (y * reach) as f32, (z * reach) as f32)
        })
        .collect();
    ColliderBuilder::convex_hull(&points).unwrap_or_else(|| ColliderBuilder::ball((size * 0.8) as f32))
}

/// One of the rocks that can come down.
#[derive(Clone, Copy, Debug)]
pub struct Rock {
    pub index: usize,
    pub size: f64,
    pub body: RigidBodyHandle,
    /// False while it waits for its turn.
    pub here: bool,
    /// Seconds until it breaks off.
    pub delay: f64,
    /// Place and turn at the end of the last tick and of the one before, 7 numbers each.
    pub pose: [f32; 14],
    /// Speed at the end of the last tick.
    pub v: Vec3,
    /// Hard knocks so far, and how hard the last one was, from 0 to 1.
    pub knocks: u32,
    pub blow: f64,
    pub quiet: f64,
    /// Comes to rest on the side of the hill. The others roll on over the edge.
    pub stays: bool,
    /// Metres along the road, and from its middle away from the hill.
    pub s: f64,
    pub out: f64,
    pub asleep: bool,
}

/// Where the hill is coming down.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    pub road: usize,
    pub sample: usize,
    /// 1 when the hill stands left of the road, for someone going toward higher samples.
    pub side: i32,
    /// Where the first stones break off, in physics coordinates.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The way down from there.
    pub dx: f64,
    pub dz: f64,
    /// Seconds since it began.
    pub age: f64,
    pub strength: f64,
}

/// A place on the hill, and how far above the road it is.
struct Ledge {
    at: Vec3,
    up: f64,
}

/// Rocks that break off steep cuttings above the hill roads, mostly while it rains. They are ordinary bodies: they bounce,
/// roll and push. The lane away from the hill always stays free, so that nobody is stuck behind them for good.
pub struct Rockfall {
    pub rocks: [Rock; ROCKS],
    /// The one that is going on, or whose rocks still lie on the road.
    pub slide: Option<Slide>,
    /// How many there have been.
    pub count: i32,
    land: Arc<Land>,
    seed: i32,
    tick: i32,
    rest: i32,
    /// Whether everything lies still, and whether tyres could touch any of it.
    still: bool,
    close: bool,
}

impl Rockfall {
    /// `seed` is that of the weather.
    pub fn new(land: Arc<Land>, sim: &mut SimWorld, seed: i32) -> Self {
        let rocks = std::array::from_fn(|index| {
            let size = ROCK_SIZES[index];
            let at = Vec3::new(0.0, -500.0 - index as f64 * 5.0, 0.0);
            let body = sim.physics.create_rigid_body(RigidBodyBuilder::dynamic().translation(to_vector(at)).linear_damping(0.05).angular_damping(0.5).ccd_enabled(true).enabled(false));
            sim.physics.create_collider(hull(index, size).density(2500.0).friction(0.85).restitution(0.16).collision_groups(groups(group::BARREL, group::ALL)), Some(body));
            Rock { index, size, body, here: false, delay: 0.0, pose: [0.0; 14], v: Vec3::ZERO, knocks: 0, blow: 0.0, quiet: 0.0, stays: false, s: 0.0, out: 0.0, asleep: false }
        });
        Self { rocks, slide: None, count: 0, land, seed, tick: 0, rest: 25, still: false, close: false }
    }

    /// Lets the hill move on by one tick. Call this before physics moves anything, with the truck's place and speed.
    pub fn step(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, weather: &JourneyWeather, happenings: &mut Happenings, p: Vec3, v: Vec3) {
        self.tick = self.tick.wrapping_add(1);
        let Some(slide) = &mut self.slide else {
            if self.tick % 60 != 0 {
                return;
            }
            self.rest -= 1;
            if self.rest < 0 && !weather.sheltered && hypot(v.x, v.z) > 2.0 && hash2(self.tick, self.seed, 711) < risk(weather) {
                self.begin(sim, flow, happenings, p, v);
            }
            return;
        };
        slide.age += STEP_SECONDS;
        let slide = *slide;
        let away = hypot(slide.x - p.x, slide.z - p.z);
        if away > PAST || (slide.age > CLEARED && (away > 70.0 || slide.age > CLEARED + 60.0)) {
            self.clear(sim, flow);
            return;
        }
        let land = self.land.clone();
        let line = &land.roads[slide.road];
        for k in 0..ROCKS {
            if self.rocks[k].delay > 0.0 {
                self.rocks[k].delay -= STEP_SECONDS;
                if self.rocks[k].delay <= 0.0 {
                    self.release(k, sim, &slide, line);
                }
            }
            let rock = &mut self.rocks[k];
            if rock.here && !rock.asleep {
                guide(rock, sim, &slide, line);
            }
        }
        if self.tick % 5 == 0 && (!self.still || slide.age <= STUCK + 2.0 || self.tick % 60 == 0) {
            self.tell(flow, &slide, line);
        }
        // Tyres only have to feel for rocks that are near them.
        if self.tick % 10 == 0 && (away < 60.0) != self.close {
            self.reach(&mut sim.ground, away < 60.0);
        }
    }

    /// Reads back what physics did, and hears what struck what.
    pub fn after_step(&mut self, sim: &mut SimWorld, happenings: &mut Happenings) {
        let Some(slide) = &self.slide else { return };
        if self.still && !self.close && self.tick % 12 != 0 {
            return;
        }
        self.still = slide.age > COMING + 1.0;
        for rock in self.rocks.iter_mut().filter(|r| r.here) {
            rock.pose.copy_within(0..7, 7);
            let body = sim.physics.body(rock.body);
            rock.asleep = !body.is_enabled() || body.is_sleeping();
            if rock.asleep {
                continue;
            }
            self.still = false;
            let (p, q, l) = (from_vector(body.translation()), from_rotation(body.rotation()), from_vector(body.linvel()));
            write_pose(&mut rock.pose[..7], p, q);
            let v = rock.v;
            let jolt = length(l.x - v.x, l.y - v.y + GRAVITY * STEP_SECONDS, l.z - v.z);
            rock.v = l;
            rock.quiet -= STEP_SECONDS;
            if jolt > 1.7 && rock.quiet <= 0.0 {
                rock.quiet = 0.14;
                rock.blow = clamp((jolt / 11.0) * (0.35 + rock.size * 1.5), 0.04, 1.0);
                rock.knocks += 1;
                happenings.add(HappeningKind::Rock, p.x, p.y, p.z, rock.blow);
            }
            // Whatever slips through the ground, or leaves the part of it that is there, is gone.
            let edge = WINDOW / 2.0 - 2.0;
            if p.x.abs() > edge || p.z.abs() > edge {
                sim.physics.set_enabled(rock.body, false);
            } else if p.y < sim.map.height_at(p.x, p.z) - 1.2 {
                put(rock, sim);
            }
        }
    }

    /// Moves everything along with a world that has been given a new middle.
    pub fn rebase(&mut self, sim: &mut SimWorld, dx: f64, dz: f64) {
        let Some(slide) = &mut self.slide else { return };
        slide.x += dx;
        slide.z += dz;
        let edge = WINDOW / 2.0 - 3.0;
        for rock in self.rocks.iter_mut().filter(|r| r.here) {
            let p = sim.physics.position(rock.body);
            let to = Vec3::new(p.x + dx, p.y, p.z + dz);
            let body = sim.physics.body_mut(rock.body);
            body.set_translation(to_vector(to), false);
            for k in [0, 7] {
                rock.pose[k] = (f64::from(rock.pose[k]) + dx) as f32;
                rock.pose[k + 2] = (f64::from(rock.pose[k + 2]) + dz) as f32;
            }
            // Rocks that are left behind stay where they lie, without ground to lie on.
            let inside = to.x.abs() < edge && to.z.abs() < edge;
            if inside != body.is_enabled() {
                body.set_enabled(inside);
            }
        }
    }

    /// Takes every rock off the road.
    pub fn clear(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic) {
        for rock in &mut self.rocks {
            put(rock, sim);
        }
        self.still = false;
        self.close = false;
        flow.rocks.clear();
        self.slide = None;
        self.rest = 100;
    }

    /// Looks for a steep place ahead of the truck, and starts a rockfall there if there is one. Tests and photographs may ask for it, too.
    pub fn begin(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, happenings: &mut Happenings, p: Vec3, v: Vec3) -> bool {
        if self.slide.is_some() {
            self.clear(sim, flow);
        }
        let origin = sim.origin;
        let Some(on) = RoadNet::new(&self.land).nearest(p.x + origin.0, p.z + origin.1, 14.0, Some(p.y)) else { return false };
        let line = &self.land.roads[on.road];
        let here = js_round(on.s / ROAD_STEP) as i64;
        let h = here.clamp(0, line.count as i64 - 1) as usize;
        let way = if v.x * f64::from(line.hx[h]) + v.z * f64::from(line.hz[h]) < 0.0 { -1 } else { 1 };
        // Far enough ahead to see it, and to stop.
        let wish = clamp(28.0 + hypot(v.x, v.z) * 5.5, NEAR, FAR) + hash2(self.tick, 1, 712) * 20.0;
        let mut best: Option<(usize, f64)> = None;
        for d in (NEAR / ROAD_STEP).ceil() as i64..=(FAR / ROAD_STEP) as i64 {
            let Ok(i) = usize::try_from(here + d * way) else { continue };
            let steep = self.steepness(origin, flow, on.road, i);
            let worth = steep - (d as f64 * ROAD_STEP - wish).abs() * 0.035;
            if steep > 0.0 && best.is_none_or(|(_, most)| worth > most) {
                best = Some((i, worth));
            }
        }
        best.is_some_and(|(i, _)| self.start(sim, flow, happenings, on.road, i))
    }

    /// Metres that the hill stands above a sample of a road, or 0 where nothing can fall on it. `origin` is the middle of
    /// the window in the world.
    pub fn steepness(&self, origin: (f64, f64), flow: &RoadTraffic, road: usize, i: usize) -> f64 {
        let line = &self.land.roads[road];
        if i < 14 || i + 15 > line.count {
            return 0.0;
        }
        let kind = line.kind[i];
        let at = |v: &[f32]| f64::from(v[i]);
        if kind < RoadKind::Highway || kind > RoadKind::Rough || at(&line.steep) < 0.45 || at(&line.drift) > 0.6 || at(&line.bend).abs() > 0.06 {
            return 0.0;
        }
        let rise = -at(&line.fall_left).min(at(&line.fall_right));
        if rise < 3.2 {
            return 0.0;
        }
        if line.built[i - 10..=i + 10].iter().any(|&b| b != Built::Open) || (i - 3..=i + 3).any(|k| line.lay[k] != 0.0 || line.kind[k] != kind) {
            return 0.0;
        }
        if self.land.settled(line.x[i], line.z[i]) > -0.35 {
            return 0.0;
        }
        let edge = WINDOW / 2.0 - 34.0;
        if (line.x[i] - origin.0).abs() > edge || (line.z[i] - origin.1).abs() > edge {
            return 0.0;
        }
        // Side roads and hairpins below would be hit as well.
        let side = f64::from(hill_side(line, i));
        let net = RoadNet::new(&self.land);
        for out in [14.0, 26.0] {
            if let Some(on) = net.nearest(line.x[i] + side * at(&line.hz) * out, line.z[i] - side * at(&line.hx) * out, 9.0, None) {
                if on.road != road || (on.s / ROAD_STEP - i as f64).abs() > 12.0 {
                    return 0.0;
                }
            }
        }
        let s = i as f64 * ROAD_STEP;
        if flow.vehicles.iter().any(|v| v.here && v.being.road == road as i32 && (v.being.s - s).abs() < 24.0) {
            return 0.0;
        }
        rise
    }

    fn start(&mut self, sim: &SimWorld, flow: &mut RoadTraffic, happenings: &mut Happenings, road: usize, sample: usize) -> bool {
        let land = self.land.clone();
        let line = &land.roads[road];
        let side = hill_side(line, sample);
        let on = f64::from(side);
        let (ux, uz) = (on * f64::from(line.hz[sample]), -on * f64::from(line.hx[sample]));
        let top = ledge(sim, line, sample as f64 * ROAD_STEP, on, 10.0);
        if top.up < 3.0 {
            return false;
        }
        self.count += 1;
        let seed = self.count * 31 + self.seed + sample as i32 * 7;
        let strength = 0.45 + 0.55 * hash2(seed, 1, 713);
        let slide = Slide { road, sample, side, x: top.at.x, y: top.at.y, z: top.at.z, dx: -ux, dz: -uz, age: 0.0, strength };
        self.slide = Some(slide);
        let many = js_round(6.0 + 8.0 * strength) as usize;
        for (i, rock) in self.rocks.iter_mut().enumerate() {
            let r = |k: i32| hash2(seed, i as i32, k);
            // The big ones are fewer, and come down after the first small ones.
            let picked = if i < 3 { r(714) < 0.35 + strength * 0.5 } else { i < many + 3 };
            rock.stays = r(715) < 0.72;
            rock.delay = if picked { WARNING + (COMING - WARNING) * (0.15 + 0.85 * r(716)) * if i < 3 { 1.0 } else { 0.8 } } else { 0.0 };
        }
        happenings.add(HappeningKind::Rockfall, top.at.x, top.at.y, top.at.z, strength);
        self.tell(flow, &slide, line);
        true
    }

    fn release(&mut self, k: usize, sim: &mut SimWorld, slide: &Slide, line: &RoadLine) {
        let rock = &mut self.rocks[k];
        let seed = self.count * 57 + self.seed;
        let r = |n: i32| hash2(seed, k as i32 * 16 + n, 717);
        let size = rock.size;
        let s = slide.sample as f64 * ROAD_STEP + (r(0) - 0.5) * (5.0 + 8.0 * slide.strength);
        let from = ledge(sim, line, s, f64::from(slide.side), 6.0 + 6.0 * r(1)).at;
        let quick = 1.2 + r(2) * 2.0;
        let slip = (r(3) - 0.5) * 1.6;
        rock.v = Vec3::new(slide.dx * quick - slide.dz * slip, 0.4, slide.dz * quick + slide.dx * slip);
        let a = r(4) * 6.283;
        let turn = Quat::new(0.0, (a / 2.0).sin(), 0.0, (a / 2.0).cos());
        let at = Vec3::new(from.x, from.y + size * 1.05, from.z);
        let body = sim.physics.body_mut(rock.body);
        body.set_enabled(true);
        body.set_translation(to_vector(at), true);
        body.set_rotation(to_rotation(turn), true);
        body.set_linvel(to_vector(rock.v), true);
        // Rolling downhill already.
        body.set_angvel(to_vector(Vec3::new((slide.dz * quick) / size * 0.6, r(5) - 0.5, (-slide.dx * quick) / size * 0.6)), true);
        for n in [0, 7] {
            write_pose(&mut rock.pose[n..n + 7], at, turn);
        }
        rock.here = true;
        rock.asleep = false;
        rock.knocks = 0;
        rock.quiet = 0.0;
        place(rock, sim.origin, slide, line);
        if self.close {
            sim.ground.add_movable(rock.body);
        }
    }

    fn reach(&mut self, ground: &mut GroundQuery, close: bool) {
        self.close = close;
        for rock in &self.rocks {
            if close && rock.here {
                ground.add_movable(rock.body);
            } else {
                ground.remove_movable(rock.body);
            }
        }
    }

    /// Lets drivers know what lies on the road.
    fn tell(&self, flow: &mut RoadTraffic, slide: &Slide, line: &RoadLine) {
        let mut falling = slide.age < COMING + 0.6;
        let (mut from, mut to, mut inner, mut outer) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        let seen = &mut flow.rocks;
        seen.clear();
        for rock in &self.rocks {
            let on = rock.here && rock.size >= NOTICED && rock.out.abs() < f64::from(line.paved[sample_at(line, rock.s)]) + rock.size * 0.5;
            let rolling = on && !rock.asleep && hypot(rock.v.x, rock.v.z) > 0.5;
            if rolling || (rock.here && !rock.asleep && rock.out < 0.0 && slide.age < RESTLESS && rock.v.y < -1.5) {
                falling = true;
            }
            if !on || rolling {
                continue;
            }
            if rock.out + rock.size > FREE + 0.12 {
                // A stray counts for itself.
                seen.push(mark(slide, line, rock.s, rock.out, rock.size, rock.size));
                continue;
            }
            from = from.min(rock.s - rock.size);
            to = to.max(rock.s + rock.size);
            inner = inner.min(rock.out - rock.size);
            outer = outer.max(rock.out + rock.size);
        }
        // While stones still fall, nobody goes past at all.
        if falling {
            seen.push(mark(slide, line, slide.sample as f64 * ROAD_STEP, 0.0, 5.0 + 5.0 * slide.strength, f64::from(line.paved[slide.sample])));
        }
        if to > from {
            let outer = outer.min(-0.27);
            seen.push(mark(slide, line, (from + to) / 2.0, (inner + outer) / 2.0, (to - from) / 2.0 + 0.2, ((outer - inner) / 2.0).max(0.1)));
        }
    }
}

/// The sample of a road that is nearest to a place along it.
fn sample_at(line: &RoadLine, s: f64) -> usize {
    clamp(js_round(s / ROAD_STEP), 0.0, (line.count - 1) as f64) as usize
}

/// 1 where the hill stands on the left of a road, and -1 where it stands on the right.
fn hill_side(line: &RoadLine, i: usize) -> i32 {
    if line.fall_left[i] < line.fall_right[i] {
        1
    } else {
        -1
    }
}

fn write_pose(out: &mut [f32], p: Vec3, q: Quat) {
    for (to, v) in out.iter_mut().zip([p.x, p.y, p.z, q.x, q.y, q.z, q.w]) {
        *to = v as f32;
    }
}

/// Chance in a second that something comes down on a road below a steep hill.
fn risk(weather: &JourneyWeather) -> f64 {
    let rain = smoothstep(0.08, 0.55, weather.now.rain);
    1.0 / 1700.0 + rain / 170.0 + (weather.wet - rain).max(0.0) / 400.0 + (weather.melt * smoothstep(3100.0, 3600.0, weather.altitude)) / 320.0
}

/// A place on the hill above the road from which something could fall about `up` metres.
fn ledge(sim: &SimWorld, line: &RoadLine, s: f64, side: f64, up: f64) -> Ledge {
    let i = sample_at(line, s);
    let (hx, hz, level) = (f64::from(line.hx[i]), f64::from(line.hz[i]), f64::from(line.level[i]));
    let rest = s - i as f64 * ROAD_STEP;
    let (cx, cz, foot) = (line.x[i] + hx * rest - sim.origin.0, line.z[i] + hz * rest - sim.origin.1, line.y[i]);
    let mut best = Ledge { at: Vec3::new(cx, foot, cz), up: -1.0 };
    let mut d = level + 0.8;
    while d < level + 15.0 {
        let (x, z) = (cx + side * hz * d, cz - side * hx * d);
        let y = sim.map.height_at(x, z);
        // Terraces hold what falls on them.
        if y - foot < (d - level) * 0.55 {
            break;
        }
        if y - foot > best.up {
            best = Ledge { at: Vec3::new(x, y, z), up: y - foot };
        }
        if best.up >= up {
            break;
        }
        d += 0.8;
    }
    best
}

fn put(rock: &mut Rock, sim: &mut SimWorld) {
    rock.delay = 0.0;
    if !rock.here {
        return;
    }
    rock.here = false;
    sim.physics.set_enabled(rock.body, false);
    sim.ground.remove_movable(rock.body);
}

/// Works out where along and across the road a rock is. Gives the nearest sample.
fn place(rock: &mut Rock, origin: (f64, f64), slide: &Slide, line: &RoadLine) -> usize {
    let (x, z) = (f64::from(rock.pose[0]) + origin.0, f64::from(rock.pose[2]) + origin.1);
    let mut best = slide.sample;
    let mut least = f64::INFINITY;
    for i in slide.sample.saturating_sub(14)..=(slide.sample + 14).min(line.count - 1) {
        let (dx, dz) = (line.x[i] - x, line.z[i] - z);
        let d = dx * dx + dz * dz;
        if d < least {
            (least, best) = (d, i);
        }
    }
    let (dx, dz) = (x - line.x[best], z - line.z[best]);
    let (hx, hz) = (f64::from(line.hx[best]), f64::from(line.hz[best]));
    rock.s = best as f64 * ROAD_STEP + dx * hx + dz * hz;
    rock.out = -f64::from(slide.side) * (dx * hz - dz * hx);
    best
}

/// Rocks lose their speed on the flat road, and those in the lane that has to stay free roll on until they are out of it.
fn guide(rock: &mut Rock, sim: &mut SimWorld, slide: &Slide, line: &RoadLine) {
    let i = place(rock, sim.origin, slide, line);
    let Rock { size, v, out, .. } = *rock;
    let paved = f64::from(line.paved[i]);
    if out < -paved - 5.0 || out > paved + 1.5 || f64::from(rock.pose[1]) > line.y[i] + size + 0.45 || slide.age > STUCK + 1.0 {
        return;
    }
    let side = f64::from(slide.side);
    let (ox, oz) = (-side * f64::from(line.hz[i]), side * f64::from(line.hx[i]));
    let speed = v.x * ox + v.z * oz;
    let flat = hypot(v.x, v.z);
    let mut push = 0.0;
    if out < -paved - if rock.stays { 0.0 } else { 0.5 } {
        // Those that reach the ditch still have the hill behind them.
        if speed < 1.8 && slide.age < RESTLESS - 4.0 {
            push = 0.75;
        }
    } else if rock.stays && out < 0.6 {
        // Broken edges bite into the road.
        let bite = flat.min((2.2 + flat * 1.5) * STEP_SECONDS) / flat.max(0.01);
        sim.physics.set_linvel(rock.body, Vec3::new(v.x * (1.0 - bite), v.y, v.z * (1.0 - bite)));
        if out + size > FREE && speed > -1.3 {
            push = -1.0;
        }
    } else if out + size > FREE && out < paved + size + 0.25 && speed < 2.4 {
        push = 1.0;
    }
    if push == 0.0 || slide.age > STUCK {
        return;
    }
    if slide.age > RESTLESS && flat < 0.3 && size >= NOTICED && slide.age > STUCK - 0.1 {
        put(rock, sim);
        return;
    }
    let body = sim.physics.body_mut(rock.body);
    let force = push * 6.5 * STEP_SECONDS * f64::from(body.mass());
    body.apply_impulse(to_vector(Vec3::new(ox * force, 0.0, oz * force)), true);
}

/// What drivers see of something that lies on the road.
fn mark(slide: &Slide, line: &RoadLine, s: f64, out: f64, half_length: f64, half_width: f64) -> Being {
    let i = sample_at(line, s);
    let aside = -f64::from(slide.side) * out;
    Being {
        road: slide.road as i32,
        s,
        aside,
        half_length,
        half_width,
        x: line.x[i] + f64::from(line.hz[i]) * aside,
        y: line.y[i],
        z: line.z[i] - f64::from(line.hx[i]) * aside,
        fixed: true,
        ..Being::new(None)
    }
}
