//! Every way through every junction, for those who drive themselves.
use std::sync::{Arc, OnceLock};

use world::{js_round, Land, RoadLine, RoadNet, Spot, Vec3, ROAD_SHAPES, ROAD_STEP};

use crate::math::clamp;

/// Which way along a road: 1 toward higher samples, or -1 toward lower ones.
pub type Way = i32;

/// One way through a junction, from one stretch of road into another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// The stretch that it leads to, and which way that is driven.
    pub stretch: usize,
    pub way: Way,
    /// True where the road simply goes on.
    pub through: bool,
    /// Metres along the old road at which the turn starts, and along the new road at which it ends.
    pub leave: f64,
    pub join: f64,
    /// Radians turned to the left.
    pub angle: f64,
    /// Whether it has to wait for a gap in the other traffic.
    pub yields: bool,
}

const STEPS: usize = 18;
/// Metres past the place where the edges of two roads part at which a turn begins or ends.
const CLEAR: f64 = 1.5;

/// The way that a vehicle takes from one road to another, as a string of points.
#[derive(Clone, Copy, Debug)]
pub struct Curve {
    pub long: f64,
    at: [f64; STEPS + 1],
    points: [Vec3; STEPS + 1],
    /// Radians for each metre where it is tightest.
    pub tight: f64,
}

impl Curve {
    pub fn new(from: &Spot, from_way: Way, to: &Spot, to_way: Way) -> Self {
        let (w1, w2) = (f64::from(from_way), f64::from(to_way));
        let (ax, az, bx, bz) = (from.hx * w1, from.hz * w1, to.hx * w2, to.hz * w2);
        let chord = (to.x - from.x).hypot(to.z - from.z);
        let angle = clamp(ax * bx + az * bz, -1.0, 1.0).acos();
        // Handles that make a turn of this angle as round as it can be.
        let handle = if angle < 0.1 { chord } else { (2.0 * chord * (angle / 4.0).tan()) / (angle / 2.0).sin() };
        let mut at = [0.0; STEPS + 1];
        let mut points = [Vec3::ZERO; STEPS + 1];
        for k in 0..=STEPS {
            let t = k as f64 / STEPS as f64;
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, 3.0 * t2 - 2.0 * t3, t3 - t2);
            points[k] = Vec3::new(
                h00 * from.x + h10 * ax * handle + h01 * to.x + h11 * bx * handle,
                from.y + (to.y - from.y) * t,
                h00 * from.z + h10 * az * handle + h01 * to.z + h11 * bz * handle,
            );
            if k > 0 {
                at[k] = at[k - 1] + (points[k].x - points[k - 1].x).hypot(points[k].z - points[k - 1].z);
            }
        }
        // Over three points, so that a short piece between two of them does not count for much.
        let heading = |k: usize| (points[k + 1].x - points[k].x).atan2(points[k + 1].z - points[k].z);
        let tight = (2..STEPS - 1).fold(0.0_f64, |most, k| {
            let turned = heading(k + 1) - heading(k - 2);
            most.max(turned.sin().atan2(turned.cos()).abs() / ((at[k + 2] + at[k + 1] - at[k - 1] - at[k - 2]) / 2.0).max(0.1))
        });
        Self { long: at[STEPS], at, points, tight }
    }

    /// The place `s` metres along it.
    pub fn spot(&self, s: f64) -> Vec3 {
        let mut k = 1;
        while k < STEPS && self.at[k] < s {
            k += 1;
        }
        let run = self.at[k] - self.at[k - 1];
        let f = (s - self.at[k - 1]) / if run == 0.0 { 1.0 } else { run };
        let (p, q) = (self.points[k - 1], self.points[k]);
        // Round from point to point, for wheels feel every corner.
        let (o, r) = (self.points[k.max(2) - 2], self.points[(k + 1).min(STEPS)]);
        let (before, after) = (self.at[k] - self.at[k.max(2) - 2], self.at[(k + 1).min(STEPS)] - self.at[k - 1]);
        let (f2, f3) = (f * f, f * f * f);
        let round = |o: f64, p: f64, q: f64, r: f64| {
            let (m, n) = ((q - o) / before.max(1e-9) * run, (r - p) / after.max(1e-9) * run);
            (2.0 * f3 - 3.0 * f2 + 1.0) * p + (f3 - 2.0 * f2 + f) * m + (3.0 * f2 - 2.0 * f3) * q + (f3 - f2) * n
        };
        Vec3::new(round(o.x, p.x, q.x, r.x), p.y + (q.y - p.y) * f, round(o.z, p.z, q.z, r.z))
    }
}

/// Knows how to get from one road to another at every junction.
pub struct Crossings {
    land: Arc<Land>,
    by_road: Vec<Vec<usize>>,
    /// Two for each stretch: toward lower samples, then toward higher ones. Worked out when first asked for.
    known: Vec<OnceLock<Vec<Crossing>>>,
}

impl Crossings {
    pub fn new(land: Arc<Land>) -> Self {
        let net = RoadNet::new(&land);
        let mut by_road: Vec<Vec<usize>> = vec![Vec::new(); land.roads.len()];
        for (k, s) in net.stretches().iter().enumerate() {
            by_road[s.road].push(k);
        }
        for list in &mut by_road {
            list.sort_by_key(|&k| net.stretches()[k].from);
        }
        let known = (0..net.stretches().len() * 2).map(|_| OnceLock::new()).collect();
        Self { land, by_road, known }
    }

    /// The stretch of a road that a place on it belongs to.
    pub fn stretch_at(&self, road: usize, s: f64) -> usize {
        let net = RoadNet::new(&self.land);
        let list = &self.by_road[road];
        list.iter().copied().find(|&k| s <= net.stretches()[k].to as f64 * ROAD_STEP).unwrap_or_else(|| list[list.len() - 1])
    }

    /// Metres along its road at which a stretch ends for someone driving that way.
    pub fn end(&self, stretch: usize, way: Way) -> f64 {
        let s = &RoadNet::new(&self.land).stretches()[stretch];
        (if way == 1 { s.to } else { s.from }) as f64 * ROAD_STEP
    }

    /// Every way on from the end of a stretch.
    pub fn from(&self, stretch: usize, way: Way) -> &[Crossing] {
        self.known[stretch * 2 + usize::from(way == 1)].get_or_init(|| self.explore(stretch, way))
    }

    fn explore(&self, stretch: usize, way: Way) -> Vec<Crossing> {
        let net = RoadNet::new(&self.land);
        let roads = &self.land.roads;
        let here = &net.stretches()[stretch];
        let node = if way == 1 { here.b } else { here.a };
        let around = &net.nodes()[node];
        let mut out = Vec::new();
        let goes_on = around.iter().any(|&k| k != stretch && net.stretches()[k].road == here.road);
        for (n, &k) in around.iter().enumerate() {
            if k == stretch || around[..n].contains(&k) {
                continue;
            }
            let there = &net.stretches()[k];
            let way2: Way = if there.a == node { 1 } else { -1 };
            let (w, w2) = (f64::from(way), f64::from(way2));
            let edge = (if way2 == 1 { there.from } else { there.to }) as f64 * ROAD_STEP;
            let end = self.end(stretch, way);
            if there.road == here.road {
                // Out of a loop that closes on itself there is no way straight on.
                if way2 == way {
                    out.push(Crossing { stretch: k, way, through: true, leave: end, join: edge, angle: 0.0, yields: false });
                }
                continue;
            }
            let (mine, other) = (&roads[here.road], &roads[there.road]);
            let they_go_on = around.iter().filter(|&&n| net.stretches()[n].road == there.road).count() > 1;
            let mut leave = end - w * 7.0;
            let mut join = edge + w2 * 7.0;
            if goes_on {
                // Off the main road into one that starts here.
                let Some(far) = self.apart(there.road, edge, way2, mine, end) else { continue };
                let b = net.spot(there.road, edge + w2 * far, 0.0);
                let (level, a) = self.beside(here.road, end, &b);
                if divided(mine, level) && ((b.x - a.x) * a.hz - (b.z - a.z) * a.hx) * w < 0.0 {
                    continue;
                }
                leave = level - w * 9.0;
                join = edge + w2 * far;
            } else if they_go_on {
                // Out of a side road onto the main one.
                let Some(far) = self.apart(here.road, end, -way, other, edge) else { continue };
                let b = net.spot(here.road, end - w * far, 0.0);
                let (level, a) = self.beside(there.road, edge, &b);
                if divided(other, level) && ((b.x - a.x) * a.hz - (b.z - a.z) * a.hx) * w2 < 0.0 {
                    continue;
                }
                leave = end - w * far;
                join = level + w2 * 9.0;
            }
            let last = |road: &RoadLine| (road.count - 1) as f64 * ROAD_STEP;
            if leave < 0.0 || leave > last(mine) || join < 0.0 || join > last(other) {
                continue;
            }
            let (a, b) = (net.spot(here.road, leave, 0.0), net.spot(there.road, join, 0.0));
            let (ax, az, bx, bz) = (a.hx * w, a.hz * w, b.hx * w2, b.hz * w2);
            let angle = (az * bx - ax * bz).atan2(ax * bx + az * bz);
            out.push(Crossing { stretch: k, way: way2, through: false, leave, join, angle, yields: they_go_on || (goes_on && angle < -0.35) });
        }
        out
    }

    /// Metres from a junction at which one road is clear of the tarmac of another, or None if they never part.
    fn apart(&self, road: usize, end: f64, away: Way, main: &RoadLine, at: f64) -> Option<f64> {
        let net = RoadNet::new(&self.land);
        let own = &self.land.roads[road];
        let middle = js_round(at / ROAD_STEP) as isize;
        for d in (4..170).step_by(2) {
            let d = f64::from(d);
            let s = end + f64::from(away) * d;
            if s < 0.0 || s > (own.count - 1) as f64 * ROAD_STEP {
                return None;
            }
            let a = net.spot(road, s, 0.0);
            let mut least = f64::INFINITY;
            let reach = (d / ROAD_STEP).ceil() as isize + 6;
            for i in (middle - reach).max(0)..=(middle + reach).min(main.count as isize - 1) {
                let i = i as usize;
                least = least.min((main.x[i] - a.x).hypot(main.z[i] - a.z) - f64::from(main.paved[i]));
            }
            if least > f64::from(own.paved[js_round(s / ROAD_STEP) as usize]) * 0.5 + CLEAR {
                return Some(d);
            }
        }
        None
    }

    /// Metres along a road, near `at`, that are level with a place, and that spot.
    fn beside(&self, road: usize, at: f64, p: &Spot) -> (f64, Spot) {
        let line = &self.land.roads[road];
        let middle = js_round(at / ROAD_STEP) as isize;
        let mut best = middle;
        let mut least = f64::INFINITY;
        for i in (middle - 48).max(0)..=(middle + 48).min(line.count as isize - 1) {
            let d = (line.x[i as usize] - p.x).hypot(line.z[i as usize] - p.z);
            if d < least {
                (least, best) = (d, i);
            }
        }
        let s = best as f64 * ROAD_STEP;
        (s, RoadNet::new(&self.land).spot(road, s, 0.0))
    }
}

fn divided(road: &RoadLine, s: f64) -> bool {
    let i = clamp(js_round(s / ROAD_STEP), 0.0, (road.count - 1) as f64) as usize;
    ROAD_SHAPES[road.kind[i] as usize].median > 0.0
}
