//! Low-speed driving inside a roadside property. Distances are measured along
//! the road and outward from it, so the same layout works on either side.
use super::*;
use std::f64::consts::FRAC_PI_2;

const RADIUS: f64 = 4.25;
pub(super) const ENTRY: f64 = 18.0;

/// The rear axle traces a quarter circle. Then the wheels straighten and
/// the vehicle rolls to the stop. Leaving retraces this path in reverse.
#[derive(Clone, Copy, Debug)]
pub(super) struct Maneuver {
    aisle: f64,
    pub(super) yaw: f64,
    distance: f64,
    start_out: Option<f64>,
    pub(super) reversing: bool,
}

impl Maneuver {
    pub(super) fn new(aisle: f64, centre: f64, axle: f64, parked: bool) -> Self {
        Self {
            aisle,
            yaw: if parked { FRAC_PI_2 } else { 0. },
            distance: if parked {
                Self::length(centre - aisle, axle)
            } else {
                0.
            },
            start_out: None,
            reversing: false,
        }
    }
    fn length(depth: f64, axle: f64) -> f64 {
        FRAC_PI_2 * RADIUS + depth - RADIUS - axle
    }
    fn pose(distance: f64, axle: f64) -> (f64, f64, f64) {
        let angle = (distance / RADIUS).min(FRAC_PI_2);
        let (s, c) = angle.sin_cos();
        let straight = (distance - FRAC_PI_2 * RADIUS).max(0.);
        (
            RADIUS * (s - 1.) + axle * c,
            RADIUS * (1. - c) + axle * s + straight,
            angle,
        )
    }
}

impl Scene {
    /// One vehicle at a time may turn or reverse within a row. Parked
    /// vehicles only retain their individual spaces.
    pub(super) fn row_busy(&self, berth: &Berth) -> bool {
        let Some(group) = berth.group() else {
            return false;
        };
        self.berths.iter().any(|other| {
            other.place == berth.place && other.group() == Some(group) && other.moving.get()
        })
    }

    pub(super) fn in_yard(&self, v: &mut RoadUser) -> bool {
        let Some(mut halt) = v.halt else { return false };
        let Some(mut visit) = halt.visit else {
            return false;
        };
        let Some(mut path) = visit.path else {
            return false;
        };
        let way = v.way();
        let left = (halt.s - v.along) * way;
        if !halt.arrived && left > ENTRY {
            return false;
        }
        if !halt.arrived && path.distance == 0. {
            // Another driver may have claimed this spot during the approach.
            if !self
                .berths
                .iter()
                .find(|b| b.id == visit.berth)
                .is_some_and(|b| self.accessible(v, b))
            {
                v.halt = None;
                return false;
            }
        }
        let axle = v.kind.wheelbase / 2.;
        let total = Maneuver::length(halt.out - path.aisle, axle);
        let turn_at = RADIUS - axle;
        let step = STEP_SECONDS;
        let old = v.speed().max(v.shunt.abs());
        let mut pace = old;
        let mut reverse = false;
        let (along, out, yaw);
        if halt.arrived {
            halt.seconds -= step;
            if halt.seconds > 0. {
                v.halt = Some(halt);
                return true;
            }
            if !path.reversing {
                let Some(b) = self.berths.iter().find(|b| b.id == visit.berth) else {
                    return false;
                };
                if self.row_busy(b) {
                    return true;
                }
                b.moving.set(true);
                path.reversing = true;
            }
            if path.distance <= 0. {
                // Pause between gears, yielding to both through traffic and
                // anybody still clearing the exit.
                let lane = self.lane_place(
                    v,
                    &self.land.roads[v.road],
                    sample_at(&self.land.roads[v.road], v.along),
                );
                let (gap, speed) = self.behind(v, lane);
                if gap >= (if speed < 0.4 { 2. } else { 6. }) + speed.max(0.) * 2.2
                    && self.look(v, lane, 12.).gap > 4.
                {
                    v.halt = None;
                    v.rested = 1.;
                }
                return true;
            }
            reverse = true;
            pace = (v.shunt.abs() + step * 1.15)
                .min(1.55)
                .min((2.4 * path.distance).sqrt().max(0.12));
            path.distance = (path.distance - pace * step).max(0.);
        }
        if reverse || left <= turn_at + 1e-6 || path.distance > 0. {
            if !reverse {
                pace = (old + step * 1.2)
                    .min(2.05)
                    .min((2.6 * (total - path.distance)).max(0.).sqrt().max(0.1));
                path.distance = (path.distance + pace * step).min(total);
            }
            let (u, d, a) = Maneuver::pose(path.distance, axle);
            along = halt.s + way * u;
            out = path.aisle + d;
            yaw = a;
        } else {
            let from = *path.start_out.get_or_insert(v.out);
            let span = ENTRY - turn_at;
            let want = (4. + 2.8 * (left - turn_at)).sqrt().min(5.);
            pace = old + clamp(want - old, -3. * step, 1.5 * step);
            let remain = (left - pace * step).max(turn_at);
            let t = (ENTRY - remain) / span;
            along = halt.s - way * remain;
            out = from + (path.aisle - from) * t * t * (3. - 2. * t);
            yaw = ((path.aisle - from) * 6. * t * (1. - t) / span).atan();
        }
        // The player can cut across a booked bay or stop in the aisle.
        // Check the next vehicle pose, including trucks outside the road net.
        let mut blocked = false;
        let a = self.net().spot(v.road, along, out * way);
        let (sn, cs) = yaw.sin_cos();
        let hx = way * (a.hx * cs + a.hz * sn);
        let hz = way * (a.hz * cs - a.hx * sn);
        for o in &self.beings {
            if v.is(o)
                || (a.y - o.y).abs() > 4.
                || (a.x - o.x).abs() > 10.
                || (a.z - o.z).abs() > 10.
            {
                continue;
            }
            // Their extents are already projected onto the road. Test both
            // vehicle axes too, so a turning bumper can clear the next stall.
            let dx = o.x - a.x;
            let dz = o.z - a.z;
            let long = dx * hx + dz * hz;
            let across = dx * hz - dz * hx;
            if !o.guest && long * (if reverse { -1. } else { 1. }) < 0. {
                continue;
            }
            let (l, w) = (v.kind.length / 2., v.kind.width / 2.);
            let (ol, ow) = visits::footprint(o, &a);
            let margin = if o.guest || o.user.is_none() {
                0.4
            } else {
                0.09
            };
            if (dx * a.hx + dz * a.hz).abs() < ol + l * cs + w * sn + margin
                && (dx * a.hz - dz * a.hx).abs() < ow + w * cs + l * sn + margin
                && long.abs() < l + ol * cs + ow * sn + margin
                && across.abs() < w + ow * cs + ol * sn + margin
            {
                blocked = true;
                break;
            }
        }
        if blocked {
            v.set(f::V, 0.);
            v.shunt = 0.;
            v.acceleration = -1.;
            return true;
        }
        if !reverse && path.distance >= total {
            halt.arrived = true;
            pace = 0.;
        }
        if reverse && path.distance <= 0. {
            pace = 0.;
        }
        v.along = along;
        v.out = out;
        path.yaw = yaw;
        visit.path = Some(path);
        halt.visit = Some(visit);
        v.halt = Some(halt);
        v.set(f::WAIT, 0.);
        v.set(f::DRIFT, 0.);
        v.set(f::V, if reverse { 0. } else { pace });
        v.shunt = if reverse { -pace } else { 0. };
        v.acceleration = clamp((pace - old) / step, -3., 1.5);
        v.veer = 0.;
        v.push = 0.;
        true
    }
}
