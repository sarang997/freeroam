//! Drivers who stop somewhere for a while: how they choose a space, get into it, rest with the engine off and get out again.
//!
//! A reservation is nothing but what its driver has in mind. So it can never be forgotten: whoever is taken off the road,
//! or changes their mind, gives the space back at once.
use super::yard::Maneuver;
use super::*;
use std::cell::Cell;
use world::ParkingLayout;

/// Room for one vehicle beside a road, offered by whoever runs the place.
#[derive(Clone, Debug)]
pub struct Berth {
    pub id: u32,
    /// Spaces of the same place have the same number here. Drivers think about a place once each time that they pass.
    pub place: u32,
    pub road: usize,
    pub way: Way,
    /// Metres along the road to its middle, and from the edge of the tarmac to the near side of whoever stands there.
    pub s: f64,
    pub gap: f64,
    /// The longest vehicle that fits.
    pub long: f64,
    /// The share of passing buses, lorries, jeeps, cars, pickups and bikes that call.
    pub draw: [f64; 6],
    taken: Cell<bool>,
    pub(super) moving: Cell<bool>,
    pub layout: ParkingLayout,
}

impl Berth {
    pub fn new(id: u32, place: u32, road: usize, way: Way, s: f64, gap: f64, long: f64) -> Self {
        Self {
            id,
            place,
            road,
            way,
            s,
            gap,
            long,
            draw: [0.0; 6],
            taken: Cell::new(false),
            moving: Cell::new(false),
            layout: ParkingLayout::Parallel,
        }
    }

    pub(super) fn group(&self) -> Option<u8> {
        match self.layout {
            ParkingLayout::Parallel => None,
            ParkingLayout::Row { group, .. } => Some(group),
        }
    }

    fn target(&self, paved: f64, v: &RoadUser, parked: bool) -> (f64, Visit) {
        let (out, path) = match self.layout {
            ParkingLayout::Parallel => (paved + self.gap + v.kind.width / 2., None),
            ParkingLayout::Row { aisle, centre, .. } => {
                // Leave a little daylight ahead of the front tyres. A short car
                // noses farther in and each driver judges the stop a little differently.
                let axle = v.kind.wheelbase / 2.;
                let judgement = (hash2(self.id as i32, v.index as i32, 988) - 0.5) * 0.21;
                let out = paved + centre + (1.38 - axle + judgement).clamp(-0.18, 0.18);
                (out, Some(Maneuver::new(paved + aisle, out, axle, parked)))
            }
        };
        (
            out,
            Visit {
                berth: self.id,
                place: self.place,
                since: if parked { 60. } else { 0. },
                path,
            },
        )
    }

    pub fn is_taken(&self) -> bool {
        self.taken.get()
    }
}

/// What makes a halt a visit.
#[derive(Clone, Copy, Debug)]
pub struct Visit {
    pub berth: u32,
    pub place: u32,
    pub(super) path: Option<Maneuver>,
    /// Seconds since it came to rest.
    pub since: f64,
}

/// Metres before a space at which a driver leaves the lane. Less than from one space to the next, so that whoever stands in
/// the one before is passed first.
const LEAVES_LANE: f64 = 14.5;
/// Metres before a space from which the indicator is on.
pub(super) const SIGNALS: f64 = 70.0;
/// Seconds that an engine still runs after the vehicle has come to rest, and that it runs before it goes.
const RUNS_ON: f64 = 1.6;
const WARMS_UP: f64 = 3.4;

impl RoadUser {
    /// The berth that it has reserved, on its way there or standing in it.
    pub fn berth(&self) -> Option<u32> {
        self.halt.and_then(|h| h.visit).map(|v| v.berth)
    }

    /// Whether it stands in its berth until somebody releases it.
    pub fn parked(&self) -> bool {
        self.halt
            .is_some_and(|h| h.visit.is_some() && h.arrived && h.seconds.is_infinite())
    }

    /// Whether its engine is off.
    pub fn silent(&self) -> bool {
        if self.service.is_some_and(|s|s.elapsed>0.5 && !s.depart){return true}
        self.parked()
            && self
                .halt
                .and_then(|h| h.visit)
                .is_some_and(|v| v.since > RUNS_ON)
    }
}

impl RoadTraffic {
    /// Register a destination at world load. Place IDs are shared across destinations.
    /// A hotel or lookout can supply its own demand and decide when to release its cars.
    pub fn register_parking(
        &mut self,
        place: u32,
        road: usize,
        way: Way,
        spaces: &[world::ParkingSpace],
    ) {
        let berths = self.berths();
        berths.retain(|b| b.place != place);
        let base = berths.iter().map(|b| b.id + 1).max().unwrap_or(0);
        berths.extend(spaces.iter().enumerate().map(|(i, p)| {
            let mut b = Berth::new(base + i as u32, place, road, way, p.s, p.gap, p.long);
            b.layout = p.layout;
            b
        }));
    }

    /// The spaces that drivers know of. Whoever runs a place sets how many of those who pass call there.
    pub fn berths(&mut self) -> &mut Vec<Berth> {
        &mut self.scene.berths
    }

    /// The trucks of players, as drivers see them.
    pub fn guests(&self) -> &[Being] {
        &self.scene.guests
    }

    /// Sends a parked vehicle on its way. It starts its engine, indicates, and waits for a gap.
    pub fn release(&mut self, index: usize) {
        if let Some(halt) = self.vehicles[index]
            .halt
            .as_mut()
            .filter(|h| h.visit.is_some() && h.seconds.is_infinite())
        {
            halt.seconds = WARMS_UP;
        }
    }

    /// Whether somebody on foot can cross a road at a place before anyone comes, if that takes them so many seconds.
    pub fn may_cross(&self, road: usize, s: f64, seconds: f64) -> bool {
        !self.scene.beings.iter().any(|o| {
            let (d, reach) = (s - o.s, o.half_length + 2.5);
            o.road == road as i32
                && (o.user.is_some() || o.guest)
                && !o.fixed
                && (d.abs() < reach && o.speed.abs() > 0.4
                    || d * o.speed > 0.0 && d.abs() < reach + o.speed.abs() * seconds)
        })
    }

    /// Puts a vehicle that is not in use into a berth, as though it had come long ago. Gives its number.
    pub fn park(&mut self, sim: &mut SimWorld, berth: u32, luck: f64) -> Option<usize> {
        let Self {
            vehicles,
            scene,
            varied_drivers,
            ..
        } = self;
        if vehicles.iter().any(|v| v.here && v.berth() == Some(berth)) {
            return None;
        }
        let b = scene.berths.iter().find(|b| b.id == berth)?.clone();
        let line = &scene.land.roads[b.road];
        let i = sample_at(line, b.s);
        // Draws among those kinds that fit, that come here at all, and that stand unused.
        let odds = |k: usize| {
            let there =
                |v: &&RoadUser| !v.here && v.name == NAMES[k] && v.kind.length + 0.3 <= b.long;
            if b.draw[k] > 0.0 && vehicles.iter().filter(there).count() > 1 {
                b.draw[k] * MIX[line.kind[i] as usize][k].max(0.02)
            } else {
                0.0
            }
        };
        let odds: [f64; 6] = std::array::from_fn(odds);
        let mut left = luck * odds.iter().sum::<f64>();
        let k = odds.iter().position(|&o| {
            left -= o;
            o > 0.0 && left <= 0.0
        })?;
        let at = vehicles
            .iter()
            .position(|v| !v.here && v.name == NAMES[k])?;
        let v = &mut vehicles[at];
        (v.dir, v.lane, v.road, v.along) = (
            b.way,
            ROAD_SHAPES[line.kind[i] as usize].lanes.len() - 1,
            b.road,
            b.s,
        );
        let (out, visit) = b.target(f64::from(line.paved[i]), v, true);
        v.out = out;
        v.fuel=crate::fuel::Tank::new(v.name,0.32+luck*0.63);
        v.shunt = 0.;
        v.reverse = 0.;
        v.broken = false;
        v.nature = if *varied_drivers {
            Nature::choose(v.name, luck)
        } else {
            &nature::PLAIN
        };
        (v.pass, v.held, v.calm, v.asks, v.waves) = (Pass::default(), 0.0, 0.0, false, false);
        v.haste = 0.86 + luck * 0.28;
        v.stretch = scene.crossings.stretch_at(b.road, v.along);
        (v.turn, v.chosen, v.passing, v.called) = (None, Chosen::Nothing, false, b.place);
        v.halt = Some(Halt {
            s: b.s,
            out: v.out,
            seconds: f64::INFINITY,
            arrived: true,
            visit: Some(visit),
        });
        (v.polite, v.quiet, v.flash, v.honks) = (0.0, 0.0, 0.0, 0);
        (v.veer, v.push) = (0.0, 0.0);
        v.state = [0.0; VEHICLE_STATE_SIZE];
        scene.note(v);
        let own = v.being;
        let meets = |o: &Being| {
            if !o.guest && own.road == o.road {
                (own.s - o.s).abs() < own.half_length + o.half_length + 0.45
                    && (own.aside - o.aside).abs() < own.half_width + o.half_width + 0.5
            } else {
                (o.x - own.x).hypot(o.z - own.z) < own.half_length + o.half_length + 1.0
                    && (o.y - own.y).abs() < 6.0
            }
        };
        // At wake-up there may not have been a traffic tick yet.
        let spot = scene.net().spot(b.road, b.s, own.aside);
        let occupied = sim.trucks.iter().any(|truck| {
            let p = truck.position(&sim.physics);
            let g = scene.turned(
                scene.admit(&p, &Vec3::new(0., 0., 0.)),
                &truck.rotation(&sim.physics),
            );
            guest_overlaps(&g, &spot, own.half_length, own.half_width)
        });
        if occupied || vehicles.iter().any(|u| u.here && meets(&u.being)) {
            return None;
        }
        let v = &mut vehicles[at];
        v.here = true;
        v.enter(&mut sim.physics, Mode::Lane);
        (v.position, v.rotation) = scene.pose(v);
        v.jumps += 1;
        Some(at)
    }
}

/// Compare against the projected footprint, including pickups outside the road network.
fn guest_overlaps(o: &Being, at: &Spot, l: f64, w: f64) -> bool {
    let (dx, dz) = (o.x - at.x, o.z - at.z);
    if (o.y - at.y).abs() > 4. {
        return false;
    }
    let (ol, ow) = footprint(o, at);
    (dx * at.hx + dz * at.hz).abs() < l + ol + 0.35
        && (dx * at.hz - dz * at.hx).abs() < w + ow + 0.35
}

pub(super) fn footprint(o: &Being, at: &Spot) -> (f64, f64) {
    if !o.guest || o.road >= 0 {
        (o.half_length, o.half_width)
    } else {
        let c = (o.hx * at.hx + o.hz * at.hz).abs();
        let s = (o.hx * at.hz - o.hz * at.hx).abs();
        if c + s < 0.5 {
            (2.3, 2.3)
        } else {
            (
                c * o.half_length + s * o.half_width,
                c * o.half_width + s * o.half_length,
            )
        }
    }
}

impl Scene {
    /// Notes which berths are spoken for, before anybody decides anything.
    pub(super) fn count_berths(&self, vehicles: &[RoadUser]) {
        for b in &self.berths {
            b.taken.set(false);
            b.moving.set(false);
        }
        for v in vehicles.iter().filter(|v| v.here) {
            let Some(id) = v.berth() else { continue };
            if let Some(b) = self.berths.iter().find(|b| b.id == id) {
                b.taken.set(true);
                if let Some(h) = v.halt {
                    b.moving.set(
                        !h.arrived || h.visit.and_then(|v| v.path).is_some_and(|p| p.reversing),
                    );
                }
            }
        }
    }

    /// Whether nothing stands in a space, or so close to it that this vehicle would touch it.
    fn vacant(&self, v: &RoadUser, road: usize, s: f64, half: f64) -> bool {
        let line = &self.land.roads[road];
        let edge = f64::from(line.paved[sample_at(line, s)]) - 0.3;
        !self.beings.iter().any(|o| {
            // People step aside.
            let counts = o.user.is_some() || o.guest || o.fixed;
            counts
                && o.road == road as i32
                && !v.is(o)
                && (o.s - s).abs() < o.half_length + half + 1.2
                && o.aside * v.way() + o.half_width > edge
                && o.aside * v.way() > 0.0
        })
    }

    pub(super) fn accessible(&self, v: &RoadUser, b: &Berth) -> bool {
        let ParkingLayout::Row { centre, .. } = b.layout else {
            return self.vacant(v, b.road, b.s, v.kind.length / 2.);
        };
        let paved =
            f64::from(self.land.roads[b.road].paved[sample_at(&self.land.roads[b.road], b.s)]);
        let at = self.net().spot(b.road, b.s, v.way() * (paved + centre));
        !self.beings.iter().any(|o| {
            if v.is(o) || (o.y - at.y).abs() > 4. {
                return false;
            }
            if o.guest {
                return guest_overlaps(o, &at, v.kind.width / 2., v.kind.length / 2.);
            }
            if o.road < 0 {
                return (o.x - at.x).hypot(o.z - at.z) < 4.8;
            }
            o.road == v.road as i32
                && (o.s - b.s).abs() < o.half_length + v.kind.width / 2. + 0.25
                && (o.aside * v.way() - paved - centre).abs()
                    < o.half_width + v.kind.length / 2. + 0.25
        })
    }

    /// Thinks about a place that comes up. Whoever fancies it reserves a space.
    pub(super) fn calls(&self, v: &mut RoadUser, line: &RoadLine) -> bool {
        if v.service.is_some() || self.berths.is_empty() || v.leaves() || v.passing || v.turn.is_some() {
            return false;
        }
        let (way, speed) = (v.way(), v.speed());
        let ahead = |b: &Berth| (b.s - v.along) * way;
        let here = |b: &&Berth| b.road == v.road && b.way == v.dir;
        let Some(first) = self
            .berths
            .iter()
            .filter(here)
            .filter(|b| ahead(b) > 0.0)
            .min_by(|a, b| ahead(a).total_cmp(&ahead(b)))
        else {
            return false;
        };
        // From where a gentle foot on the brake is enough.
        if first.place == v.called || ahead(first) > clamp(speed * speed / 1.8 + 25.0, 45.0, 150.0)
        {
            return false;
        }
        let place = first.place;
        v.called = place;
        let dice = |k: i32| {
            hash2(
                v.index as i32 + v.jumps as i32 * 64,
                place as i32 ^ self.tick.wrapping_mul(7),
                k,
            )
        };
        if dice(961) > first.draw[nth(v.name)] {
            return false;
        }
        // Keep the long lay-by for coaches and goods vehicles when a car
        // fits in the yard. Break ties deterministically without allocating.
        let fits = |b: &&Berth| {
            b.place == place
                && !b.taken.get()
                && v.kind.length + 0.3 <= b.long
                && ahead(b) > speed * speed / 3.2 + 19.0
                && !self.row_busy(b)
                && self.accessible(v, b)
        };
        let score = |b: &Berth| b.long + dice(962i32.wrapping_add(b.id as i32));
        let Some(b) = self
            .berths
            .iter()
            .filter(here)
            .filter(fits)
            .min_by(|a, b| score(a).total_cmp(&score(b)))
        else {
            return false;
        };
        b.taken.set(true);
        b.moving.set(true);
        let (out, visit) = b.target(f64::from(line.paved[sample_at(line, b.s)]), v, false);
        v.halt = Some(Halt {
            s: b.s,
            out,
            seconds: f64::INFINITY,
            arrived: false,
            visit: Some(visit),
        });
        true
    }

    /// Where somebody who is about to stop wants to be across the road, and whether they still can. None once they gave up.
    pub(super) fn draws_in(&self, v: &mut RoadUser, line: &RoadLine, i: usize) -> f64 {
        let Some(halt) = v.halt else {
            return self.lane_place(v, line, i);
        };
        if halt.visit.is_some_and(|visit| visit.path.is_some()) {
            if let Some(b) = self.berths.iter().find(|b| Some(b.id) == v.berth()) {
                if !self.accessible(v, b) {
                    v.halt = None;
                }
            }
            return self.lane_place(v, line, i);
        }
        // A deep coach bay needs a longer approach to straighten both axles.
        let run = if halt.out - f64::from(line.paved[i]) - v.kind.width / 2. > 0.8 {
            22.
        } else {
            LEAVES_LANE
        };
        if halt.visit.is_none() || halt.arrived || (halt.s - v.along) * v.way() <= run {
            return halt.out;
        }
        if !self.vacant(v, v.road, halt.s, v.being.half_length) {
            // Somebody was quicker.
            v.halt = None;
        }
        self.lane_place(v, line, i)
    }

    /// Lets somebody rest who stands in a space. True while there is nothing for the driver to do.
    pub(super) fn rests(&self, v: &mut RoadUser) -> bool {
        if !v.parked() {
            return false;
        }
        if let Some(visit) = v.halt.as_mut().and_then(|h| h.visit.as_mut()) {
            visit.since += STEP_SECONDS;
        }
        v.set(f::V, 0.0);
        v.set(f::WAIT, 0.0);
        (v.push, v.veer, v.shunt) = (0.0, 0.0, 0.0);
        v.acceleration *= 0.8;
        true
    }
}
