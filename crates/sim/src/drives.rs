//! Drivers for tests, benchmarks and the pictures behind the menu. Deterministic for a given truck state.

use crate::controls::{ControlInput, NEUTRAL_INPUT};
use crate::math::{clamp, sign, yaw_of};
use crate::physics::Physics;
use crate::truck::Truck;
use world::{Highway, Trail};

/// Tick-indexed script that exercises throttle, steering, braking, reverse and range.
pub fn scripted_input(tick: u32) -> ControlInput {
    let t = f64::from(tick) / 60.0;
    let input = NEUTRAL_INPUT;
    if t < 1.0 {
        input
    } else if t < 4.0 {
        ControlInput { throttle: 1.0, ..input }
    } else if t < 6.5 {
        ControlInput { throttle: 0.7, steer: 1.0, ..input }
    } else if t < 9.0 {
        ControlInput { throttle: 0.7, steer: -1.0, ..input }
    } else if t < 10.5 {
        ControlInput { brake: 1.0, ..input }
    } else if t < 13.0 {
        ControlInput { brake: 0.8, steer: 0.5, low_range: true, ..input }
    } else if t < 14.0 {
        ControlInput { handbrake: true, ..input }
    } else {
        ControlInput { throttle: 1.0, low_range: true, ..input }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Waypoint {
    pub x: f64,
    pub z: f64,
    /// Target speed in m/s on the way to this point.
    pub speed: f64,
    pub low_range: bool,
    /// A place deep in a tunnel. It is passed once the truck has come out of the other end.
    pub tunnel: bool,
}

/// Simple closed-loop driver used by tests and benchmarks.
#[derive(Clone, Debug)]
pub struct RouteDriver {
    pub index: usize,
    pub laps: u32,
    /// Ticks spent going nowhere, then ticks left of backing out. Only looping drivers do this.
    still: u32,
    backing: u32,
    route: Vec<Waypoint>,
    looping: bool,
}

impl RouteDriver {
    pub fn new(route: impl Into<Vec<Waypoint>>, looping: bool) -> Self {
        Self { index: 0, laps: 0, still: 0, backing: 0, route: route.into(), looping }
    }

    pub fn finished(&self) -> bool {
        self.index >= self.route.len()
    }

    pub fn drive(&mut self, truck: &Truck, physics: &Physics) -> ControlInput {
        let speed = truck.forward_speed(physics);
        let Some(target) = self.route.get(self.index).copied() else {
            return ControlInput { brake: if speed > 0.5 { 1.0 } else { 0.0 }, handbrake: true, ..NEUTRAL_INPUT };
        };
        let p = truck.position(physics);
        let (dx, dz) = (target.x - p.x, target.z - p.z);
        let gap = (dx * dx + dz * dz).sqrt();
        if if target.tunnel { gap > 200.0 } else { gap < 4.0 } {
            self.index += 1;
            if self.looping && self.finished() {
                self.index = 0;
                self.laps += 1;
            }
        }
        let error = dx.atan2(dz) - yaw_of(truck.rotation(physics));
        let error = error.sin().atan2(error.cos());
        let over = speed - target.speed;
        let steer = clamp(error * 2.2, -1.0, 1.0);
        if self.looping {
            self.still = if speed.abs() < 0.3 { self.still + 1 } else { 0 };
            if self.still > 90 {
                self.backing = 130;
            }
            if self.backing > 0 {
                self.backing -= 1;
                self.still = 0;
                return ControlInput { throttle: 0.0, brake: 0.7, steer: -steer, handbrake: false, low_range: false };
            }
        }
        ControlInput {
            throttle: clamp(-over * 0.6, 0.0, 1.0),
            brake: if over > 1.5 { clamp((over - 1.5) * 0.3, 0.0, 1.0) } else { 0.0 },
            steer,
            handbrake: false,
            low_range: target.low_range,
        }
    }
}

/// Which part of a trail to follow, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Follow {
    pub from: Option<usize>,
    /// Below `from` it is driven backwards.
    pub to: Option<usize>,
    /// Metres to the left of the middle.
    pub offset: f64,
    pub low_range: bool,
}

/// Waypoints along part of a trail, slower where it bends.
pub fn follow_trail(trail: &Trail, top_speed: f64, options: Follow) -> Vec<Waypoint> {
    let last = trail.count as i64 - 1;
    let from = options.from.map_or(0, |v| v as i64);
    let to = options.to.map_or(last, |v| v as i64);
    let way = (to - from).signum();
    let at = |i: i64| i.clamp(0, last) as usize;
    // Curvature from the headings eight metres either side, looking a little ahead.
    let heading = |k: i64| (trail.x[at(k + 4)] - trail.x[at(k - 4)]).atan2(trail.z[at(k + 4)] - trail.z[at(k - 4)]);
    let mut points = Vec::new();
    let mut i = from;
    while way != 0 && (to - i) * way >= 0 {
        let mut bend = 0.0_f64;
        for ahead in [0, 8, 16] {
            let turn = heading(at(i + (ahead + 6) * way) as i64) - heading(at(i + (ahead - 6) * way) as i64);
            bend = bend.max(turn.sin().atan2(turn.cos()).abs() / 12.0);
        }
        let h = heading(i);
        points.push(Waypoint {
            x: trail.x[i as usize] + h.cos() * options.offset,
            z: trail.z[i as usize] - h.sin() * options.offset,
            speed: top_speed.min((3.2 / bend.max(0.004)).sqrt()),
            low_range: options.low_range,
            tunnel: false,
        });
        i += 6 * way;
    }
    points
}

/// Up a trail and back down it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThereAndBack {
    pub from: usize,
    pub to: Option<usize>,
    /// Metres right of the middle both ways, so that opposing trucks can pass.
    pub aside: f64,
    pub up: f64,
    pub down: f64,
}

impl Default for ThereAndBack {
    fn default() -> Self {
        Self { from: 20, to: None, aside: 0.0, up: 11.0, down: 9.0 }
    }
}

pub fn there_and_back(trail: &Trail, options: ThereAndBack) -> Vec<Waypoint> {
    let ThereAndBack { from, aside, up, down, .. } = options;
    let to = options.to.unwrap_or(trail.count - 40);
    let mut route = follow_trail(trail, up, Follow { from: Some(from), to: Some(to), offset: -aside, low_range: false });
    route.extend(follow_trail(trail, down, Follow { from: Some(to), to: Some(from), offset: aside, low_range: false }));
    route
}

/// Once around the highway in the left-hand lane and through the tunnel, starting just outside a mouth. `way` 1 climbs.
pub fn highway_lap(highway: &Highway, way: i32, top_speed: f64) -> Vec<Waypoint> {
    let Highway { road, lane, portals, .. } = highway;
    let (from, to, end) = if way == 1 { (portals[0] + 26, portals[1] - 14, portals[1]) } else { (portals[1] - 26, portals[0] + 14, portals[0]) };
    let way = f64::from(way);
    let h = way * sign(road.x[portals[1]] - road.x[portals[1] - 5]);
    // The mouths face along X, so the lane is a plain shift along Z.
    let mut route = follow_trail(road, top_speed, Follow { from: Some(from), to: Some(to), offset: way * lane, low_range: false });
    route.push(Waypoint { x: road.x[end] + h * 6.0, z: road.z[end] - h * lane, speed: top_speed, low_range: false, tunnel: true });
    route
}

const fn go(x: f64, z: f64, speed: f64) -> Waypoint {
    Waypoint { x, z, speed, low_range: false, tunnel: false }
}
const fn crawl(x: f64, z: f64, speed: f64) -> Waypoint {
    Waypoint { x, z, speed, low_range: true, tunnel: false }
}

/// Two loops around points either side of the spawn pad.
pub const FIGURE_EIGHT: [Waypoint; 11] = [
    go(0.0, -20.0, 7.0),
    go(12.0, -8.0, 6.0),
    go(16.0, 4.0, 6.0),
    go(8.0, 14.0, 6.0),
    go(0.0, 4.0, 6.0),
    go(-4.0, -8.0, 6.0),
    go(-12.0, -20.0, 6.0),
    go(-16.0, -32.0, 6.0),
    go(-8.0, -42.0, 6.0),
    go(0.0, -32.0, 6.0),
    go(0.0, -20.0, 6.0),
];

/// Longer tour used for benchmarks: pad, bumps, climb, creek and back.
pub const PROVING_LAP: [Waypoint; 18] = [
    go(0.0, -20.0, 10.0),
    go(24.0, -30.0, 7.0),
    go(32.0, -22.0, 5.0),
    go(32.0, 4.0, 4.0),
    go(18.0, 22.0, 8.0),
    go(-6.0, 36.0, 8.0),
    crawl(-12.0, 46.0, 7.0),
    crawl(-12.0, 78.0, 6.0),
    go(-12.0, 104.0, 7.0),
    go(-44.0, 112.0, 7.0),
    go(-62.0, 80.0, 9.0),
    go(-62.0, 50.0, 9.0),
    crawl(-78.0, 30.0, 6.0),
    crawl(-94.0, 10.0, 6.0),
    go(-92.0, -14.0, 7.0),
    crawl(-76.0, -24.0, 6.0),
    go(-55.0, -30.0, 8.0),
    go(-20.0, -42.0, 9.0),
];
