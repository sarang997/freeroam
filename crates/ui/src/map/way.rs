//! Ways along the roads, their turns, and what a driver has to be told about them.

use crate::theme::thousands;
use std::sync::{Arc, OnceLock};
use world::{js_round, js_sign, Land, Leg, OnRoad, PlaceData, PlaceKind, RoadNet, RoadSample, ROAD_SHAPES, ROAD_STEP};

/// How much faster the roads can be driven than the usual pace on them. Robots need 44.6 minutes from Delhi to Manali,
/// and the paces alone would give 56.
const BRISK: f64 = 1.26;
/// Metres from a junction at which its directions are compared, because side roads leave main roads at a slant.
const ARM: f64 = 40.0;
/// Metres that the truck may be beyond the end of a leg before it counts as having missed the turn.
const SLACK: f64 = 26.0;
/// Seconds off the way, or facing the wrong way, before anything is said.
const LOST: f64 = 2.2;
const BACKWARD: f64 = 1.2;

/// Metres along the road from the middle of a place to where it ends.
pub fn reach(kind: PlaceKind) -> f64 {
    match kind {
        PlaceKind::City => 420.0,
        PlaceKind::Town => 240.0,
        PlaceKind::Village => 110.0,
        PlaceKind::Sight | PlaceKind::Pass => 90.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    KeepLeft,
    KeepRight,
    SharpLeft,
    SharpRight,
    StraightOn,
}

impl Side {
    pub const fn words(self) -> &'static str {
        match self {
            Side::Left => "Left",
            Side::Right => "Right",
            Side::KeepLeft => "Keep left",
            Side::KeepRight => "Keep right",
            Side::SharpLeft => "Sharp left",
            Side::SharpRight => "Sharp right",
            Side::StraightOn => "Straight on",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Turn {
    /// Metres at the wheel from the start of the way.
    pub at: f64,
    pub side: Side,
    /// The next town after it, or the destination.
    pub toward: String,
    /// Number of the leg that begins there.
    pub leg: usize,
}

/// What is still to be driven.
#[derive(Clone, Copy, Debug)]
pub struct Left {
    pub metres: f64,
    /// Real kilometres, as the stones beside the road count them.
    pub km: f64,
    pub seconds: f64,
}

/// Seconds from the start of each road to each of its samples, worked out when first asked for.
#[derive(Debug, Default)]
pub struct Times(Vec<OnceLock<Vec<f32>>>);

impl Times {
    pub fn new(land: &Land) -> Self {
        Self((0..land.roads.len()).map(|_| OnceLock::new()).collect())
    }

    fn of(&self, land: &Land, road: usize) -> &[f32] {
        self.0[road].get_or_init(|| {
            let r = &land.roads[road];
            let mut list = vec![0f32; r.count];
            for i in 1..r.count {
                list[i] = (list[i - 1] as f64 + ROAD_STEP / (ROAD_SHAPES[r.kind[i] as usize].pace * BRISK)) as f32;
            }
            list
        })
    }
}

/// Which way a turn goes, from the angle between the old direction and the new one. Positive is left.
pub fn side_of(angle: f64, forks: bool) -> Side {
    let size = angle.abs();
    let left = angle > 0.0;
    match () {
        _ if size < 0.32 && !forks => Side::StraightOn,
        _ if size < 0.62 => if left { Side::KeepLeft } else { Side::KeepRight },
        _ if size > 2.3 => if left { Side::SharpLeft } else { Side::SharpRight },
        _ => if left { Side::Left } else { Side::Right },
    }
}

/// +1 toward higher samples, -1 toward lower ones, and 0 for a leg without length.
fn sense(leg: &Leg) -> f64 {
    js_sign(leg.to as f64 - leg.from as f64)
}

/// A place along a way, and the metres to it from the start.
#[derive(Clone, Debug)]
pub struct Pass {
    /// Number of the place in the list of all places.
    pub place: usize,
    pub at: f64,
}

/// A way along the roads to a place, with its turns.
pub struct Way {
    pub legs: Vec<Leg>,
    pub to: PlaceData,
    pub turns: Vec<Turn>,
    /// Places along it, in order.
    pub passes: Vec<Pass>,
    pub metres: f64,
    /// Metres at the wheel to the start of each leg.
    starts: Vec<f64>,
    /// Metres between the end of each leg and the start of the next, which are not always in the same place.
    gaps: Vec<f64>,
    land: Arc<Land>,
    times: Arc<Times>,
}

/// Where a spot on a road lies along a way.
#[derive(Clone, Copy, Debug)]
pub struct Located {
    pub at: f64,
    pub leg: usize,
}

impl Way {
    pub fn new(land: &Arc<Land>, times: &Arc<Times>, legs: Vec<Leg>, to: PlaceData) -> Self {
        let mut starts = Vec::with_capacity(legs.len());
        let mut sum = 0.0;
        for leg in &legs {
            starts.push(sum);
            sum += leg.to.abs_diff(leg.from) as f64 * ROAD_STEP;
        }
        let gaps = (0..legs.len())
            .map(|k| {
                let Some(next) = legs.get(k + 1) else { return 0.0 };
                let (r, q) = (&land.roads[legs[k].road], &land.roads[next.road]);
                (r.x[legs[k].to] - q.x[next.from]).hypot(r.z[legs[k].to] - q.z[next.from])
            })
            .collect();
        let mut passes = Vec::new();
        for (leg, start) in legs.iter().zip(&starts) {
            let first = passes.len();
            for (number, p) in land.data.places.iter().enumerate() {
                if p.road == leg.road && p.sample >= leg.from.min(leg.to) && p.sample <= leg.from.max(leg.to) {
                    passes.push(Pass { place: number, at: start + p.sample.abs_diff(leg.from) as f64 * ROAD_STEP });
                }
            }
            passes[first..].sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        let mut way = Self { legs, to, turns: Vec::new(), passes, metres: sum, starts, gaps, land: land.clone(), times: times.clone() };
        way.turns = (1..way.legs.len())
            .map(|k| {
                let at = way.starts[k] + way.beyond(k - 1);
                let next = way.passes.iter().map(|p| (&land.data.places[p.place], p.at)).find(|(p, there)| *there > at + 60.0 && !matches!(p.kind, PlaceKind::Village | PlaceKind::Sight));
                Turn { at, side: way.side(&way.legs[k - 1], &way.legs[k]), toward: next.map_or(&way.to, |(p, _)| p).name.clone(), leg: k }
            })
            // Going straight on is what everyone does without being told.
            .filter(|t| t.side != Side::StraightOn)
            .collect();
        way
    }

    /// The leg and the metres along the way of a place on a road, or nothing when it is not on the way. The spot nearest
    /// to `about` counts.
    pub fn locate(&self, road: usize, s: f64, about: f64) -> Option<Located> {
        let mut best: Option<Located> = None;
        for (k, leg) in self.legs.iter().enumerate() {
            let (a, b) = (leg.from as f64 * ROAD_STEP, leg.to as f64 * ROAD_STEP);
            let slack = SLACK + self.gaps[k];
            if leg.road != road || s < a.min(b) - slack || s > a.max(b) + slack {
                continue;
            }
            let at = self.starts[k] + ((s - a) * sense(leg)).max(0.0).min((b - a).abs());
            if best.is_none_or(|b| (at - about).abs() < (b.at - about).abs()) {
                best = Some(Located { at, leg: k });
            }
        }
        best
    }

    /// The leg at some metres along the way.
    pub fn leg_at(&self, at: f64) -> usize {
        self.starts.iter().rposition(|&s| s <= at).unwrap_or(0)
    }

    /// Metres from the start of the way to the start of a leg.
    pub fn start_of(&self, leg: usize) -> f64 {
        self.starts[leg]
    }

    /// The road and the sample at some metres along the way.
    pub fn sample_at(&self, at: f64) -> (usize, usize) {
        let k = self.leg_at(at);
        let leg = &self.legs[k];
        let done = (at - self.starts[k]).max(0.0) / ROAD_STEP;
        let i = js_round(leg.from as f64 + sense(leg) * done).clamp(leg.from.min(leg.to) as f64, leg.from.max(leg.to) as f64);
        (leg.road, i as usize)
    }

    /// What is still to be driven from `at` metres along it.
    pub fn left(&self, at: f64) -> Left {
        let (mut km, mut seconds) = (0.0, 0.0);
        let here = self.leg_at(at);
        for (k, leg) in self.legs.iter().enumerate().skip(here) {
            let now = if k == here { self.sample_at(at).1 } else { leg.from };
            let times = self.times.of(&self.land, leg.road);
            let line = &self.land.roads[leg.road];
            km += (line.km[leg.to] as f64 - line.km[now] as f64).abs();
            seconds += (times[leg.to] as f64 - times[now] as f64).abs();
        }
        Left { metres: (self.metres - at).max(0.0), km, seconds }
    }

    /// Metres from the end of a leg to where its road really passes the next one, which is where to turn off.
    fn beyond(&self, k: usize) -> f64 {
        let gap = self.gaps[k];
        if gap < SLACK {
            return 0.0;
        }
        let (leg, next) = (&self.legs[k], &self.legs[k + 1]);
        let (r, q) = (&self.land.roads[leg.road], &self.land.roads[next.road]);
        let around = (gap / ROAD_STEP).ceil() as usize;
        let (mut best, mut least) = (leg.to, gap);
        for i in leg.to.saturating_sub(around)..=(leg.to + around).min(r.count - 1) {
            let d = (r.x[i] - q.x[next.from]).hypot(r.z[i] - q.z[next.from]);
            if d < least {
                (best, least) = (i, d);
            }
        }
        (best as f64 - leg.to as f64) * sense(leg) * ROAD_STEP
    }

    fn side(&self, before: &Leg, after: &Leg) -> Side {
        let (r, q) = (&self.land.roads[before.road], &self.land.roads[after.road]);
        let arm = (ARM / ROAD_STEP) as i64;
        let (w, v) = (sense(before) as i64, sense(after) as i64);
        let spot = |x: &[f64], z: &[f64], i: i64| {
            let k = i.clamp(0, x.len() as i64 - 1) as usize;
            (x[k], z[k])
        };
        let (to, from) = (before.to as i64, after.from as i64);
        let (cx, cz) = spot(&r.x, &r.z, to);
        let (px, pz) = spot(&r.x, &r.z, to - w * arm);
        let (ox, oz) = spot(&q.x, &q.z, from + v * arm);
        let (sx, sz) = spot(&q.x, &q.z, from);
        let (in_x, in_z, out_x, out_z) = (cx - px, cz - pz, ox - sx, oz - sz);
        let angle = (out_x * in_z - out_z * in_x).atan2(out_x * in_x + out_z * in_z);
        // Where the old road goes on as well, what matters is on which side of it the new one leaves.
        let on = to + w * arm;
        if on < 0 || on > r.count as i64 - 1 {
            return side_of(angle, false);
        }
        let (nx, nz) = spot(&r.x, &r.z, on);
        let (go_x, go_z) = (nx - cx, nz - cz);
        let beside = (out_x * go_z - out_z * go_x).atan2(out_x * go_x + out_z * go_z);
        side_of(if js_sign(beside) == js_sign(angle) { angle } else { beside * 0.5 }, true)
    }
}

/// The shortest way between two points on the roads, or nothing when there is none.
pub fn find_way(land: &Arc<Land>, times: &Arc<Times>, start: RoadSample, to: &PlaceData) -> Option<Way> {
    let legs = RoadNet::new(land).route(start, RoadSample { road: to.road, sample: to.sample })?;
    Some(Way::new(land, times, legs, to.clone()))
}

/// Where the truck is on the roads.
#[derive(Clone, Copy, Debug)]
pub struct Fix {
    pub on: Option<OnRoad>,
    /// Whether it faces toward higher samples of that road.
    pub up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideEvent {
    Arrived,
    NewWay,
}

/// Follows the truck along a way, and finds another when it leaves it.
pub struct Guide {
    pub way: Option<Arc<Way>>,
    /// Metres along the way.
    pub at: f64,
    /// Facing away from the destination.
    pub wrong: bool,
    land: Arc<Land>,
    times: Arc<Times>,
    /// Number of the leg that the truck is on.
    leg: usize,
    to: Option<PlaceData>,
    off: f64,
    back: f64,
}

impl Guide {
    pub fn new(land: Arc<Land>) -> Self {
        let times = Arc::new(Times::new(&land));
        Self { way: None, at: 0.0, wrong: false, land, times, leg: 0, to: None, off: 0.0, back: 0.0 }
    }

    pub fn destination(&self) -> Option<&PlaceData> {
        self.to.as_ref()
    }

    pub fn times(&self) -> &Arc<Times> {
        &self.times
    }

    /// Chooses where to go, or nowhere. The way is worked out from the next fix.
    pub fn choose(&mut self, to: Option<PlaceData>) {
        self.to = to;
        self.way = None;
        (self.at, self.off, self.back, self.leg) = (0.0, 0.0, 0.0, 0);
        self.wrong = false;
    }

    pub fn follow(&mut self, fix: &Fix, dt: f64) -> Option<GuideEvent> {
        let to = self.to.clone()?;
        let on = fix.on?;
        if self.way.is_none() {
            self.plan(&on, &to);
            // It may stand the wrong way round from the start, which is worth saying at once.
            self.back = BACKWARD;
        }
        let way = self.way.clone()?;
        let Some(found) = way.locate(on.road, on.s, self.at) else {
            self.off += dt;
            if self.off < LOST {
                return None;
            }
            // Somebody who drives on the wrong way was already told.
            let told = self.wrong;
            self.plan(&on, &to);
            self.back = BACKWARD;
            return (!told).then_some(GuideEvent::NewWay);
        };
        self.at = found.at;
        self.leg = found.leg;
        self.off = 0.0;
        if way.metres - found.at < reach(to.kind) * 0.5 {
            self.choose(None);
            return Some(GuideEvent::Arrived);
        }
        let leg = &way.legs[found.leg];
        self.back = if (leg.to > leg.from) != fix.up { self.back + dt } else { 0.0 };
        self.wrong = self.back > BACKWARD;
        None
    }

    /// The next turn and the metres to it, or nothing when the road only has to be followed.
    pub fn turn(&self) -> Option<(&Turn, f64)> {
        let turn = self.way.as_ref()?.turns.iter().find(|t| t.leg > self.leg && t.at > self.at - 30.0)?;
        Some((turn, (turn.at - self.at).max(0.0)))
    }

    pub fn left(&self) -> Option<Left> {
        self.way.as_ref().map(|w| w.left(self.at))
    }

    fn plan(&mut self, on: &OnRoad, to: &PlaceData) {
        let last = self.land.roads[on.road].count - 1;
        let sample = (js_round(on.s / ROAD_STEP).max(0.0) as usize).min(last);
        self.way = find_way(&self.land, &self.times, RoadSample { road: on.road, sample }, to).map(Arc::new);
        (self.at, self.off, self.leg) = (0.0, 0.0, 0);
    }
}

/// Metres to a turn, rounded as far as they matter.
pub fn near(metres: f64) -> String {
    let step = if metres < 200.0 { 10.0 } else { 50.0 };
    thousands((js_round(metres / step) * step) as i64)
}

/// Time at the wheel in words.
pub fn lasting(seconds: f64) -> String {
    let minutes = (js_round(seconds / 60.0) as i64).max(1);
    if minutes < 60 { format!("{minutes} min") } else { format!("{} h {} min", minutes / 60, minutes % 60) }
}

pub fn distance(km: f64) -> String {
    if km < 10.0 { format!("{:.1} km", km.max(0.1)) } else { format!("{} km", thousands(js_round(km) as i64)) }
}

/// What the driver has to do next, in one line.
pub fn advice(guide: &Guide) -> String {
    let Some(to) = guide.destination() else { return String::new() };
    if guide.way.is_none() {
        return format!("Find a road to reach {}", to.name);
    }
    if guide.wrong {
        return format!("Turn round, {} is behind you", to.name);
    }
    match guide.turn() {
        None => format!("Follow the road to {}", to.name),
        Some((turn, metres)) if metres < 15.0 => format!("{} here to {}", turn.side.words(), turn.toward),
        Some((turn, metres)) => format!("{} to {} in {} m", turn.side.words(), turn.toward, near(metres)),
    }
}
