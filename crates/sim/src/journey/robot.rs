//! A driver for tests and benchmarks.
use std::sync::Arc;

use world::{js_round, js_sign, Built, Land, Leg, RoadLine, RoadNet, Spot, ROAD_SHAPES, ROAD_STEP};

use super::crossings::Way;
use super::road_traffic::RoadTraffic;
use crate::controls::{ControlInput, NEUTRAL_INPUT};
use crate::math::{clamp, yaw_of};
use crate::world::SimWorld;

/// Drives a truck along a journey, in the left lane and at a sensible speed. Tests and benchmarks use it to see every road.
pub struct RoadRobot {
    pub legs: Vec<Leg>,
    pub leg: usize,
    /// Metres along the current road.
    pub s: f64,
    /// Metres from the truck to the line it should be on.
    pub astray: f64,
    /// Times it had to back out of something.
    pub stuck: u32,
    pub travelled: f64,
    /// How far it trusts the road, as a share of a dry one. On snow and ice it brakes earlier and takes bends slowly.
    pub trust: f64,
    /// Which lane of a wide road it drives in, and whether it is on the wrong side to get past something.
    chosen: Option<usize>,
    passing: bool,
    mull: i32,
    land: Arc<Land>,
    top: f64,
    grip: f64,
    still: u32,
    backing: u32,
    lane: Option<f64>,
}

/// 1 toward higher samples, -1 toward lower ones, and 0 for a leg that ends where it begins.
fn way_of(leg: &Leg) -> f64 {
    js_sign(leg.to as f64 - leg.from as f64)
}

fn start_of(leg: &Leg) -> f64 {
    leg.from as f64 * ROAD_STEP
}

fn end_of(leg: &Leg) -> f64 {
    leg.to as f64 * ROAD_STEP
}

fn sample_at(line: &RoadLine, s: f64) -> usize {
    clamp(js_round(s / ROAD_STEP), 0.0, (line.count - 1) as f64) as usize
}

impl RoadRobot {
    /// Drives like the original does when it is not told otherwise.
    pub fn new(land: Arc<Land>, legs: Vec<Leg>) -> Self {
        Self::with(land, legs, 30.0, 3.4)
    }

    /// `top` is in m/s. `grip` is the sideways acceleration it dares to use in bends.
    pub fn with(land: Arc<Land>, legs: Vec<Leg>, top: f64, grip: f64) -> Self {
        let s = start_of(&legs[0]);
        Self { legs, leg: 0, s, astray: 0.0, stuck: 0, travelled: 0.0, trust: 1.0, chosen: None, passing: false, mull: 0, land, top, grip, still: 0, backing: 0, lane: None }
    }

    pub fn finished(&self) -> bool {
        self.leg >= self.legs.len()
    }

    /// Metres left to drive.
    pub fn left(&self) -> f64 {
        let rest = self.legs.iter().enumerate().skip(self.leg);
        rest.map(|(i, leg)| (end_of(leg) - if i == self.leg { self.s } else { start_of(leg) }).abs()).sum()
    }

    /// What it does in this tick with the first truck of a world. `traffic` is everyone else on the road, if it has to mind them.
    pub fn drive(&mut self, sim: &SimWorld, traffic: Option<&RoadTraffic>) -> ControlInput {
        let truck = &sim.trucks[0];
        let speed = truck.forward_speed(&sim.physics);
        if self.finished() {
            return ControlInput { brake: if speed > 0.5 { 1.0 } else { 0.0 }, handbrake: true, ..NEUTRAL_INPUT };
        }
        let land = self.land.clone();
        let net = RoadNet::new(&land);
        let at = truck.position(&sim.physics);
        let (px, pz) = (at.x + sim.origin.0, at.z + sim.origin.1);
        let (leg, here) = loop {
            let leg = self.legs[self.leg];
            let here = self.keep_level(&net, &leg, px, pz);
            if (end_of(&leg) - self.s) * way_of(&leg) >= 6.0 {
                break (leg, here);
            }
            self.leg += 1;
            if self.finished() {
                return ControlInput { brake: 1.0, ..NEUTRAL_INPUT };
            }
            self.s = start_of(&self.legs[self.leg]);
        };
        let road = &land.roads[leg.road];
        let way = way_of(&leg);
        let turn = way as Way;
        let i = sample_at(road, self.s);
        let lanes = ROAD_SHAPES[road.kind[i] as usize].lanes;
        // It changes lanes over a few seconds, also where the road itself becomes narrower.
        let wanted_lane = self.pick_lane(traffic, leg.road, turn, speed, lanes, f64::from(road.paved[i]));
        let lane = self.lane.map_or(wanted_lane, |lane| lane + clamp(wanted_lane - lane, -0.025, 0.025));
        self.lane = Some(lane);
        // Look far ahead on straights, but close by in bends, where aiming across the corner would cut it.
        let next = (i as i64 + i64::from(turn) * 2).clamp(0, road.count as i64 - 1) as usize;
        let turning = f64::from(road.bend[i]).abs() + f64::from(road.bend[next]).abs();
        let reach = clamp(4.2 + speed.max(0.0) * 0.62, 4.2, (5.5 / turning.max(0.02).sqrt()).max(5.0));
        let ahead = self.point(&net, self.leg, self.s + way * reach, lane);
        let off = (px - here.x) * here.hz - (pz - here.z) * here.hx - way * lane;
        self.astray = off.abs();

        let mut wanted = self.pace(&land, &leg, speed);
        if let Some(traffic) = traffic {
            // Both where it is and where it is going must be free.
            let mut heed = |out: f64| {
                let front = traffic.ahead(leg.road, self.s, turn, way * out, 0.95, 160.0);
                if front.gap < 160.0 {
                    let lead = front.speed.max(0.0);
                    wanted = wanted.min((lead * lead + 2.0 * 2.4 * (front.gap - 4.5 - speed.max(0.0) * 0.45).max(0.0)).sqrt());
                }
            };
            heed(lane);
            if wanted_lane != lane {
                heed(wanted_lane);
            }
        }

        let error = (ahead.x - px).atan2(ahead.z - pz) - yaw_of(truck.rotation(&sim.physics));
        let error = error.sin().atan2(error.cos());
        // Drifting off the line is corrected as well as pointing the wrong way.
        let steer = clamp(error * (2.7 - (speed * 0.05).min(1.3)) - clamp(off * way * 0.12, -0.3, 0.3), -1.0, 1.0);
        self.still = if speed.abs() < 0.3 { self.still + 1 } else { 0 };
        if self.still > 150 {
            self.backing = 150;
            self.stuck += 1;
            self.still = 0;
        }
        if self.backing > 0 {
            self.backing -= 1;
            return ControlInput { brake: 0.7, steer: -steer, ..NEUTRAL_INPUT };
        }
        let over = speed - wanted;
        ControlInput { throttle: clamp(0.25 - over * 0.6, 0.0, 1.0), brake: if over > 0.8 { clamp((over - 0.8) * 0.35, 0.0, 1.0) } else { 0.0 }, steer, ..NEUTRAL_INPUT }
    }

    /// Moves the marker along the road until it is level with the truck. Gives the place that it was compared with last.
    fn keep_level(&mut self, net: &RoadNet, leg: &Leg, px: f64, pz: f64) -> Spot {
        let way = way_of(leg);
        let mut here = net.spot(leg.road, self.s, 0.0);
        for turn in 0..6 {
            if turn > 0 {
                here = net.spot(leg.road, self.s, 0.0);
            }
            let along = ((px - here.x) * here.hx + (pz - here.z) * here.hz) * way;
            if along.abs() < 0.4 {
                break;
            }
            let step = clamp(along, -4.0, 4.0);
            // A road does not start before its beginning.
            if (self.s + step * way - start_of(leg)) * way < 0.0 {
                break;
            }
            self.s += step * way;
            self.travelled += step;
        }
        here
    }

    /// The speed that is right here, slowing in good time for whatever is coming.
    fn pace(&self, land: &Land, leg: &Leg, speed: f64) -> f64 {
        let trust = self.trust;
        let brakes = 2.0 * 2.6 * trust;
        let mut wanted = self.top * (0.4 + 0.6 * trust);
        let (mut r, mut s, mut w, mut left, mut l) = (&land.roads[leg.road], self.s, way_of(leg), end_of(leg), self.leg);
        let far = 20.0 + (speed * speed * 0.2) / trust;
        let mut d = 0.0;
        while d < far {
            if (left - s - w * d) * w < 0.0 {
                l += 1;
                let Some(next) = self.legs.get(l) else {
                    return wanted.min((2.0 * 2.2 * d.max(0.5)).sqrt());
                };
                // Junctions are taken slowly.
                wanted = wanted.min((16.0 * trust + brakes * d).sqrt());
                r = &land.roads[next.road];
                w = way_of(next);
                s = start_of(next) - w * d;
                left = end_of(next);
            } else {
                let k = sample_at(r, s + w * d);
                let shape = &ROAD_SHAPES[r.kind[k] as usize];
                let bend = f64::from(r.bend[k]).abs().max(f64::from(r.bend[k.saturating_sub(1)]).abs() * 0.7);
                let (top, hold) = if shape.sealed { (self.top, 1.0) } else { (9.5, 0.6) };
                let slow = top.min(((self.grip * trust * hold) / bend.max(1e-4)).sqrt()).min(if r.built[k] == Built::Tunnel { 22.0 } else { 99.0 });
                wanted = wanted.min((slow * slow + brakes * d).sqrt());
            }
            d += ROAD_STEP;
        }
        wanted
    }

    /// The lane to be in, as metres left of the middle: past slow lorries, and round whatever stands in the way.
    fn pick_lane(&mut self, traffic: Option<&RoadTraffic>, road: usize, turn: Way, speed: f64, lanes: &[f64], paved: f64) -> f64 {
        let way = f64::from(turn);
        let mut chosen = self.chosen.filter(|&k| k < lanes.len()).unwrap_or_else(|| lanes.len().saturating_sub(2));
        self.chosen = Some(chosen);
        let own = lanes[chosen];
        let Some(traffic) = traffic else { return own };
        self.mull -= 1;
        if self.mull < 0 {
            self.mull = 20;
            let ahead = traffic.ahead(road, self.s, turn, way * own, 0.95, 120.0);
            if lanes.len() > 1 {
                for k in [chosen.wrapping_sub(1), chosen + 1] {
                    let Some(&lane) = lanes.get(k) else { continue };
                    let there = traffic.ahead(road, self.s, turn, way * lane, 0.95, 120.0);
                    let back = traffic.ahead(road, self.s + way * 4.0, -turn, way * lane, 0.95, 40.0);
                    if there.gap > ahead.gap + 18.0 && back.gap > 6.0 + (-back.speed - speed).max(0.0) * 2.5 {
                        chosen = k;
                        break;
                    }
                }
                self.chosen = Some(chosen);
            } else if self.passing {
                let level = traffic.ahead(road, self.s - way * 9.0, turn, way * own, 0.95, 26.0);
                let facing = traffic.ahead(road, self.s, turn, -way * own.min(paved - 1.0), 0.95, 110.0);
                if level.gap > 24.0 {
                    self.passing = false;
                } else if facing.other.is_some() && facing.speed < 0.3 && facing.gap < 12.0 + speed.max(0.0) * 3.4 {
                    // Someone is coming. It drops back behind whoever it meant to pass.
                    self.passing = false;
                    if speed < 2.0 {
                        self.backing = 130;
                    }
                }
            } else if let Some(other) = ahead.other {
                if ahead.gap < 22.0 && ahead.speed < 7.0 && ahead.speed > -0.6 && own > 0.0 && traffic.may_pass(road, self.s, turn, speed, ahead.gap, other) {
                    self.passing = true;
                }
            }
        }
        if self.passing && lanes.len() == 1 {
            -lanes[0].min(paved - 1.0)
        } else {
            lanes[chosen]
        }
    }

    /// A place further along the journey, past junctions where needed.
    fn point(&self, net: &RoadNet, l: usize, s: f64, lane: f64) -> Spot {
        let leg = &self.legs[l];
        let way = way_of(leg);
        let over = (s - end_of(leg)) * way;
        let Some(next) = self.legs.get(l + 1).filter(|_| over > 0.0) else { return net.spot(leg.road, s, way * lane) };
        let turn = way_of(next);
        let inner = ROAD_SHAPES[self.land.roads[next.road].kind[next.from] as usize].lanes[0];
        net.spot(next.road, start_of(next) + turn * over, turn * lane.min(inner))
    }
}
