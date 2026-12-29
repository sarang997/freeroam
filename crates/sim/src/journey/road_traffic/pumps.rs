//! The visit owns the reservation. Removing a traffic slot frees the pump
//! and permits a replacement dispatch, including after a traffic reset.
use super::*;
use crate::fuel::{Delivery, Grade, Network};
use world::Station;

#[derive(Clone, Copy, Debug)]
pub struct Visit {
    pub id: usize,
    pub lane: usize,
    pub elapsed: f64,
    pub depart: bool,
    pub order: Option<Delivery>,
    site: Station,
    from: f64,
    /// Which end of the station this driver entered from.
    pub side: f64,
    waited: f64,
    remaining: f64,
    finished: f64,
}
impl Visit {
    pub fn connected(&self) -> bool {
        self.elapsed >= 2. && self.finished == 0.
    }
    pub(super) fn u(self, v: &RoadUser) -> f64 {
        (v.along - self.site.s) * v.way()
    }
    fn new(v: &RoadUser, id: usize, site: Station, lane: usize, order: Option<Delivery>) -> Self {
        let fill = 0.64 + 0.36 * hash2(v.index as i32, v.jumps as i32, 413);
        Self {
            id,
            lane,
            site,
            from: v.out,
            side: v.way() * f64::from(site.way),
            waited: 0.,
            elapsed: 0.,
            remaining: (v.fuel.capacity * fill - v.fuel.litres).max(0.),
            order,
            finished: 0.,
            depart: false,
        }
    }
    fn service(&mut self, v: &mut RoadUser, net: &mut Network) {
        self.elapsed += STEP_SECONDS;
        if self.elapsed < 2.0 {
            return;
        }
        let stock = &mut net.stock[self.id];
        if self.finished == 0. {
            if let Some(load) = &mut self.order {
                if !stock.receive(load, STEP_SECONDS) {
                    return;
                }
                net.delivered += 1;
            } else {
                let rate = if v.kind.length > 6. { 3.8 } else { 1.2 };
                let sent = stock.dispense(&mut v.fuel, self.remaining, STEP_SECONDS, rate);
                self.remaining -= sent;
                if sent > 0. && self.remaining > 1e-6 {
                    return;
                }
            }
        }
        self.finished += STEP_SECONDS;
        if self.finished > 2.5 {
            self.depart = true;
        }
    }
}

// Stations are generated on straight segments with 40 metres of clear road
// either side. A taper or a divider anywhere across either turn rules it out.
fn can_cross(median: &[f32], centre: usize) -> bool {
    median.get(centre.saturating_sub(10)..=centre + 10).is_some_and(|span| span.len() == 21 && span.iter().all(|&m| m <= 0.))
}

impl RoadTraffic {
    pub(super) fn service_stations(&mut self, sim: &mut SimWorld, x: f64, z: f64, cut: bool) {
        if self.fuel.stock.is_empty() {
            return;
        }
        let tick = self.scene.tick;
        // Sightseeing can move the traffic window kilometres from the player.
        // Never bind the truck to a pump just because the camera is over one.
        let (focus_x, focus_z) = self.focus.unwrap_or((x, z));
        let mut near = None;
        let land = self.scene.land.clone();
        for (id, &site) in land.stations.iter().enumerate() {
            let active = (cut || tick % 12 == 0) && (site.x - focus_x).abs().max((site.z - focus_z).abs()) <= 440.;
            if !active && (site.x - x).abs().max((site.z - z).abs()) > 26. {
                continue;
            }
            let (u, d) = site.local(x, z);
            if u.abs() < 2.4 && !cut && (self.near[0].y - site.y).abs() < 2. {
                for lane in 0..site.lanes {
                    if (d - site.lane(lane)).abs() < 1.02
                        && !self
                            .vehicles
                            .iter()
                            .any(|v| v.service.is_some_and(|s| s.id == id && s.lane == lane && s.elapsed > 0. && !s.depart))
                    {
                        near = Some((id, lane));
                    }
                }
            }
            if !active {
                continue;
            }
            let mut counts = [0usize; 3];
            // A pump island can be used in either direction, but a queue
            // must never face the customer already parked at its head.
            let mut reverse = [false; 3];
            let mut tanker = false;
            for v in &self.vehicles {
                if let Some(s) = v.service.filter(|s| s.id == id) {
                    counts[s.lane] += 1;
                    reverse[s.lane] = s.side < 0.;
                    tanker |= s.order.is_some();
                }
            }
            if let Some((_, k)) = near.filter(|p| p.0 == id) {
                counts[k] += 1;
            }
            let order = self.fuel.stock[id].order();
            if order.is_some() && !tanker && counts[site.last()] == 0 && (cut || tick % 180 == 0) {
                // The road boundary currently supplies loaded trucks. A depot
                // can later accept this same order and provide its own route.
                let line = &land.roads[site.road];
                for back in ((if cut { 29 } else { 60 })..140).step_by(7) {
                    let i = (site.s / ROAD_STEP) as i32 - back * site.way;
                    if i < 6 || i + 6 >= line.count as i32 {
                        continue;
                    }
                    let i = i as usize;
                    let dist = hypot(line.x[i] - focus_x, line.z[i] - focus_z);
                    if dist < if cut { 35. } else { HIDDEN } || dist > 620. || line.built[i] != Built::Open {
                        continue;
                    }
                    if !cut && self.gaze.is_some_and(|g| !g.misses(&land, line.x[i], line.y[i], line.z[i])) {
                        continue;
                    }
                    self.luck += 1;
                    if let Some(k) = self.spawn(sim, site.road, i, VehicleName::Lorry, Some(site.way)) {
                        let v = &mut self.vehicles[k];
                        let load = self.fuel.stock[id].dispatch(id);
                        v.tanker = true;
                        v.service = Some(Visit::new(v, id, site, site.last(), load));
                        counts[site.last()] += 1;
                        break;
                    }
                }
            }
            // Populate an already open forecourt only on a camera cut.
            if cut
                && self.bustle > 0.
                && site.local(focus_x, focus_z).0.abs() > 12.
                && counts[0] == 0
                && self.fuel.stock[id].bins.iter().all(|r| r.litres >= 1.)
            {
                let i = (site.s / ROAD_STEP) as usize;
                let (first, second) = match id % 4 {
                    0 => (VehicleName::Bike, VehicleName::Car),
                    1 => (VehicleName::Car, VehicleName::Jeep),
                    2 => (VehicleName::Pickup, VehicleName::Bike),
                    _ => (VehicleName::Jeep, VehicleName::Car),
                };
                for (kind, offset) in [(first, 1.), (second, -8.)] {
                    if offset < 0. && site.lanes == 2 && id % 2 == 0 {
                        break;
                    }
                    let Some(k) = self.place_vehicle(
                        sim,
                        site.road,
                        i,
                        kind,
                        Some(site.way),
                        Some((site.s + offset * site.way as f64, site.paved + site.lane(0))),
                    ) else {
                        break;
                    };
                    let v = &mut self.vehicles[k];

                    v.fuel.litres = v.fuel.capacity * 0.23;
                    v.set(f::V, 0.);
                    v.service = Some(Visit::new(v, id, site, 0, None));
                    self.scene.note(v);
                    (v.position, v.rotation) = self.scene.pose(v);
                    counts[0] += 1;
                }
            }
            let line = &land.roads[site.road];
            let centre = sample_at(line, site.s);
            let undivided = can_cross(&line.median, centre);
            for v in &mut self.vehicles {
                let crossing = v.dir != site.way;
                if !v.here
                    || v.service.is_some()
                    || v.road != site.road
                    || (crossing && !undivided)
                    || v.broken
                    || v.turn.is_some()
                    || v.halt.is_some()
                    || v.passing
                    || v.mode() != Mode::Lane
                {
                    continue;
                }
                let ahead = (site.s - v.along) * v.way();
                if !(78.0..135.).contains(&ahead) || v.fuel.share() > 0.22 + 0.22 * hash2(v.index as i32, id as i32, 215) {
                    continue;
                }
                if self.fuel.stock[id].bins[v.fuel.grade as usize].litres < 1. {
                    continue;
                }
                let long = v.kind.length > 6.;
                let best = (0..site.lanes)
                    .filter(|&i| {
                        let diesel = i == site.last();
                        (counts[i] == 0 || (!crossing && !reverse[i]))
                            && (!long || diesel)
                            && (!diesel || (order.is_none() && v.fuel.grade == Grade::Diesel))
                            && counts[i] < if long { 1 } else { 2 }
                    })
                    .min_by_key(|&i| counts[i] * 5 + i);
                if let Some(k) = best {
                    reverse[k] = crossing;
                    v.service = Some(Visit::new(v, id, site, k, None));
                    counts[k] += 1;
                }
            }
        }
        if !cut {
            let v = sim.trucks[0].linvel(&sim.physics);
            let off = !sim.trucks[0].running && hypot(v.x, v.z) < 0.24;
            self.fuel.attend(near, off, &mut sim.trucks[0].fuel, STEP_SECONDS);
        }
    }
}

impl Scene {
    // Project other traffic onto the strip swept by a right turn. This is
    // checked before committing, never halfway across the oncoming lane.
    fn crossing_clear(&self, v: &RoadUser, visit: &Visit, entering: bool) -> bool {
        let a = visit.site;
        let (lo, hi) = if entering { (-38., -13.) } else { (10., 42.) };
        let seconds = if entering { 5.2 } else { 6.6 } + v.kind.length * 0.16;
        self.beings.iter().all(|o| {
            if v.is(o) || (o.y - a.y).abs() > 6. {
                return true;
            }
            let (along, d) = a.local(o.x, o.z);
            let u = along * visit.side;
            let forward = (o.vx * a.hx + o.vz * a.hz) * visit.side;
            let across = o.vx * a.hz - o.vz * a.hx;
            let margin = o.half_length + 1.8;
            // During entry we already own the far lane. A vehicle following
            // us in that lane can wait behind us as usual.
            let inner = if entering { -a.paved } else { -2. * a.paved };
            if d + o.half_width + across.max(0.) * 2. < inner || d - o.half_width + across.min(0.) * 2. > 1. {
                return true;
            }
            if u + margin + forward.max(0.) * seconds < lo || u - margin + forward.min(0.) * seconds > hi {
                return true;
            }
            // The vehicle that has just passed will be clear by arrival.
            (forward < -1. && u + margin + forward * 1.5 < lo) || (forward > 1. && u - margin + forward * 1.5 > hi)
        })
    }

    // A service lane is a continuous through path. It runs parallel to the
    // road beside the dispenser and eases into the outer traffic lane.
    pub(super) fn forecourt(&self, v: &mut RoadUser, net: &mut Network) -> bool {
        let Some(mut visit) = v.service else { return false };
        let site = visit.site;
        let u = visit.u(v);
        if v.road != site.road
            || v.way() != visit.side * f64::from(site.way)
            || v.broken
            || u > 36.
            || v.halt.is_some()
            || v.curve().is_some()
        {
            v.service = None;
            return false;
        }
        // Once connected, the vehicle is motionless. Do not scan the entire
        // road, solve an approach curve or integrate the brakes at 60 Hz.
        if visit.elapsed > 0. && !visit.depart {
            visit.service(v, net);
            v.service = Some(visit);
            return true;
        }
        let crossing = visit.side < 0.;
        if u < if crossing { -44. } else { -36. } {
            visit.from = v.out;
            v.service = Some(visit);
            return false;
        }
        let line = &self.land.roads[v.road];
        let target = visit.side * (site.paved + site.lane(visit.lane));
        let lanes = ROAD_SHAPES[line.kind[sample_at(line, v.along)] as usize].lanes;
        let exit = lanes[lanes.len() - 1];
        let path = |u: f64| {
            let t = ((36. - u.abs()) / 28.).clamp(0., 1.);
            let from = if u < 0. { visit.from } else { exit };
            from + (target - from) * t * t * (3. - 2. * t)
        };
        let mut room = if visit.depart { 100. } else { (1. - u).max(0.) };
        if crossing && u <= -36. && !self.crossing_clear(v, &visit, true) {
            room = room.min((-36. - u).max(0.));
            if room < 0.05 {
                visit.waited += STEP_SECONDS;
                // Give up rather than hold a queue indefinitely on the road.
                if visit.waited > 7. {
                    v.service = None;
                    return false;
                }
            }
        }
        if crossing && visit.depart && u <= 10. && !self.crossing_clear(v, &visit, false) {
            room = room.min((10. - u).max(0.));
        }
        for o in &self.beings {
            if v.is(o) || (o.y - site.y).abs() > 5. || (o.x - site.x).abs().max((o.z - site.z).abs()) > 80. {
                continue;
            }
            let (along, d) = site.local(o.x, o.z);
            let along = along * visit.side;
            let delta = along - u;
            let clearance = v.kind.width * 0.5 + o.half_width + 0.32;
            if delta > 0. && delta < 24. && (visit.side * path(along.min(36.)) - site.paved - d).abs() < clearance {
                room = room.min((delta - v.kind.length * 0.5 - o.half_length - 1.3).max(0.));
            }
            if !visit.depart && u < -4. && (d - site.lane(visit.lane)).abs() < clearance && along.abs() < 5. {
                room = room.min((-9. - u).max(0.));
            }
            if !crossing && visit.depart && u < 14. && d < 0. && d > -site.paved && along < 25. && along > -38. && o.speed.abs() > 1. {
                room = room.min((10. - u).max(0.));
            }
        }
        let speed = v.speed();
        let wanted = (room * 3.2).sqrt().min(4.6);
        let pace = (speed + (wanted - speed).clamp(-4. * STEP_SECONDS, 1.65 * STEP_SECONDS)).min(room / STEP_SECONDS);
        let slope = (path(u + 0.25) - path(u - 0.25)) * 2.;
        let du = pace * STEP_SECONDS / (1. + slope * slope).sqrt();
        v.along += v.way() * du;
        v.out = path(u + du);
        v.set(f::V, pace);
        v.set(f::DRIFT, slope);
        v.acceleration += ((pace - speed) / STEP_SECONDS - v.acceleration) * 0.14;
        if u >= 0.98 && !visit.depart && pace < 0.1 && net.nearby != Some((visit.id, visit.lane)) {
            v.set(f::V, 0.);
            v.acceleration = 0.;
            visit.service(v, net);
        }
        if u + du >= 36. {
            v.service = None;
            v.lane = lanes.len() - 1;
            v.set(f::DRIFT, 0.);
            v.push = 0.;
            v.veer = 0.;
        } else {
            v.service = Some(visit);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_at_either_ramp_blocks_a_crossing() {
        let mut median = [0.; 25];
        assert!(can_cross(&median, 12));
        for k in [2, 12, 22] {
            median[k] = 0.5;
            assert!(!can_cross(&median, 12));
            median[k] = 0.;
        }
    }

    #[test]
    fn opposite_customer_waits_at_both_crossings_and_keeps_direction() {
        let land = Arc::new(Land::load(include_bytes!("../../../../../assets/himachal.world")).unwrap().enliven().with_stations());
        let (id, &a) = land.stations.iter().enumerate().min_by_key(|(_, a)| (a.x + 992.).hypot(a.z + 12890.) as u32).unwrap();
        let p = a.at(-45., -2.);
        let (_, mut sim) = crate::Roaming::new(land.clone(), world::SpawnPad { x: p.x, z: p.z, yaw: 0. }, crate::Supply::Here);
        let mut flow = RoadTraffic::new(land.clone(), &mut sim);
        flow.bustle = 0.;
        flow.scene.origin = sim.origin;
        let i = (a.s / ROAD_STEP) as usize;
        let k = flow.spawn(&mut sim, a.road, i.saturating_add_signed(24 * a.way as isize), VehicleName::Car, Some(-a.way)).unwrap();
        flow.vehicles[k].fuel.litres = 2.;
        flow.service_stations(&mut sim, p.x, p.z, true);
        let v = &mut flow.vehicles[k];
        let visit = v.service.unwrap();
        assert_eq!((visit.id, visit.side), (id, -1.));
        v.along = a.s + 43. * a.way as f64;
        v.set(f::V, 4.);
        let blocker = |u| {
            let b = a.at(u, -2.);
            Being { x: b.x, y: b.y, z: b.z, ..Being::new(None) }
        };
        // A vehicle still some distance away, but approaching fast.
        let mut approaching = blocker(-40.);
        approaching.vx = a.hx * 16.;
        approaching.vz = a.hz * 16.;
        flow.scene.beings.push(approaching);
        assert!(!flow.scene.crossing_clear(v, &visit, true));
        flow.scene.beings.clear();
        flow.scene.beings.push(blocker(21.));
        for _ in 0..60 * 4 {
            assert!(flow.scene.forecourt(v, &mut flow.fuel));
        }
        assert!((visit.u(v) + 36.).abs() < 0.1);
        assert!(v.speed() < 0.1);
        // A permanent blockage must not turn into a permanent traffic jam.
        for _ in 0..60 * 8 {
            if !flow.scene.forecourt(v, &mut flow.fuel) {
                break;
            }
        }
        assert!(v.service.is_none());
        v.service = Some(visit);
        flow.scene.beings.clear();
        for _ in 0..60 * 18 {
            assert!(flow.scene.forecourt(v, &mut flow.fuel));
            if v.service.unwrap().connected() {
                break;
            }
        }
        assert!(v.service.unwrap().connected());
        let at = flow.scene.locate(v, 0., 0.);
        let (u, d) = a.local(at.x, at.z);
        assert!((u + 1.).abs() < 0.05 && (d - a.lane(visit.lane)).abs() < 0.01);
        flow.scene.beings.push(blocker(-22.));
        for _ in 0..60 * 60 {
            assert!(flow.scene.forecourt(v, &mut flow.fuel));
        }
        assert!(v.fuel.share() > 0.6);
        assert!((visit.u(v) - 10.).abs() < 0.1);
        flow.scene.beings.clear();
        for _ in 0..60 * 14 {
            if !flow.scene.forecourt(v, &mut flow.fuel) {
                break;
            }
        }
        assert!(v.service.is_none());
        assert!(visit.u(v) >= 36. && v.dir == -a.way && v.out > 0.);
    }
}
