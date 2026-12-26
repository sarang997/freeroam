//! Boards, stones and panels beside the roads.
use std::f64::consts::FRAC_PI_4;
use std::fmt::Write;
use std::sync::OnceLock;

use super::cells::Cells;
use super::climate::REAL_HEIGHT;
use super::homes::{plot_at, row_home};
use super::land::{with_pieces, Land, OpenTunnel};
use super::net::{tunnels_of, RoadNet};
use super::pack::{Built, PlaceData, PlaceKind, RoadKind, ROAD_STEP};
use super::roads::{line_of, RoadLine};
use super::sites::{beside_road, sites_of};
use super::things::in_the_way;
use crate::noise::{hash2, js_round, js_sign};
use crate::surfaces::Surface;
use crate::types::{BoxProp, Vec3, Xz};

/// What a board looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignLook {
    Route,
    Place,
    Summit,
    Stone,
    Tunnel,
    Notice,
    Hairpin,
    Warning,
    Limit,
}

impl SignLook {
    /// The word that keys are made of.
    const fn name(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::Place => "place",
            Self::Summit => "summit",
            Self::Stone => "stone",
            Self::Tunnel => "tunnel",
            Self::Notice => "notice",
            Self::Hairpin => "hairpin",
            Self::Warning => "warning",
            Self::Limit => "limit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignTone {
    Green,
    Blue,
    White,
    Yellow,
    Orange,
}

impl SignTone {
    /// The word that keys are made of.
    const fn name(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Blue => "blue",
            Self::White => "white",
            Self::Yellow => "yellow",
            Self::Orange => "orange",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SignMark {
    Left,
    Right,
    SteepUp,
    SteepDown,
    Rocks,
    Bridge,
    School,
    Cattle,
    Horn,
    #[default]
    None,
}

impl SignMark {
    /// The word that keys are made of.
    const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::SteepUp => "steepUp",
            Self::SteepDown => "steepDown",
            Self::Rocks => "rocks",
            Self::Bridge => "bridge",
            Self::School => "school",
            Self::Cattle => "cattle",
            Self::Horn => "horn",
            Self::None => "none",
        }
    }
}

/// One line of a board. `arrow` counts eighths of a turn to the left: 0 is ahead, 2 is left and -2 is right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignRow {
    pub text: String,
    pub km: Option<f64>,
    pub arrow: Option<i32>,
}

/// A post or beam in the board's own axes: x to the right of whoever reads it, y up, z toward them. Middle, then half size.
pub type Strut = [f64; 6];

/// A board, stone or panel beside or above a road.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub look: SignLook,
    pub tone: SignTone,
    pub mark: SignMark,
    pub rows: Vec<SignRow>,
    /// Real altitude, kilometre of the road, number of a bend, percent of a slope or a speed, by what it is.
    pub number: i32,
    /// Foot of its middle, in world coordinates.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unit direction that it faces, toward the traffic that it is for.
    pub fx: f64,
    pub fz: f64,
    pub wide: f64,
    pub tall: f64,
    /// Metres from its foot to its lower edge.
    pub up: f64,
    pub struts: Vec<Strut>,
    /// Whether its posts stop a truck.
    pub solid: bool,
    /// The same for boards that show the same.
    pub key: String,
    pub road: usize,
    pub sample: usize,
    /// 1 for those who drive toward higher samples, and -1 for the others.
    pub way: i32,
}

/// Short lines for the yellow boards of the mountain roads.
pub const SAFETY: [[&str; 2]; 30] = [
    ["Drive like the view", "is worth the wait"], ["The mountain has time.", "Take some too"], ["Hot chai ahead.", "Arrive to drink it"], ["Slow wheels", "see more snow"],
    ["This bend gives", "no second take"], ["A horn for the bend,", "a smile for the cow"], ["Your mother called.", "She said go slowly"], ["Low gear,", "high spirits"],
    ["Leave the racing", "to the river"], ["Wide sky,", "narrow road"], ["Gaze at the stars", "from a parked car"], ["The next bend", "keeps its secrets"],
    ["Hands cut this road.", "Treat it kindly"], ["Clouds may overtake.", "You should not"], ["You read this in time.", "Well driven"], ["A calm foot", "climbs any pass"],
    ["Let the goats", "win this one"], ["Rest the engine,", "feed the soul"], ["Home is a place", "you reach gently"], ["Brake early,", "boast later"],
    ["The hills were here first.", "Give way"], ["Keep left,", "keep laughing"], ["Beds are for dreams.", "Bends are not"], ["Stop for the photo,", "not in the photo"],
    ["Snow falls softly.", "Trucks do not"], ["Sing loudly,", "steer softly"], ["The valley looks best", "from the road"], ["Patience is", "the strongest gear"],
    ["No hurry today.", "The peaks will wait"], ["Seat belts hug", "like family"],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal<'a> {
    pub place: usize,
    pub name: &'a str,
    pub km: f64,
    pub size: u32,
}

/// The distances that a `Guide` looks up. `Land` keeps one with its signs.
#[derive(Clone, Debug)]
pub struct GuideTable {
    /// Real kilometres from every place to every junction, place by place.
    far: Vec<f64>,
    /// The stretch that each place lies on.
    homes: Vec<usize>,
    sizes: Vec<u32>,
}

/// Goals that are worth naming from far away.
const GOALS: [&str; 12] = ["Delhi", "Ambala", "Chandigarh", "Shimla", "Mandi", "Kullu", "Manali", "Keylong", "Kaza", "Rampur", "Reckong Peo", "Dharamshala"];

impl GuideTable {
    fn new(net: RoadNet<'_>) -> Self {
        let places = &net.land.data.places;
        let (stretches, nodes) = (net.stretches(), net.nodes());
        let n = nodes.len();
        let homes: Vec<usize> = places.iter().map(|p| stretch_at(net, p.road, p.sample)).collect();
        let size = |p: &PlaceData| match p.kind {
            _ if GOALS.contains(&p.name.as_str()) => 4,
            PlaceKind::City => 3,
            PlaceKind::Town => 2,
            _ => 1,
        };
        let lengths: Vec<f64> = stretches.iter().map(|s| between(net.land, s.road, s.from, s.to)).collect();
        let mut far = vec![f64::INFINITY; places.len() * n];
        let mut done = vec![false; n];
        for ((p, &home), row) in places.iter().zip(&homes).zip(far.chunks_exact_mut(n)) {
            let s = stretches[home];
            row[s.a] = between(net.land, p.road, p.sample, s.from);
            row[s.b] = row[s.b].min(between(net.land, p.road, p.sample, s.to));
            done.fill(false);
            loop {
                let mut at = None;
                for i in 0..n {
                    if !done[i] && row[i] < f64::INFINITY && at.is_none_or(|at: usize| row[i] < row[at]) {
                        at = Some(i);
                    }
                }
                let Some(at) = at else { break };
                done[at] = true;
                for &e in &nodes[at] {
                    let t = stretches[e];
                    let other = if t.a == at { t.b } else { t.a };
                    row[other] = row[other].min(row[at] + lengths[e]);
                }
            }
        }
        Self { far, homes, sizes: places.iter().map(size).collect() }
    }
}

fn between(land: &Land, road: usize, a: usize, b: usize) -> f64 {
    let km = &land.roads[road].km;
    (f64::from(km[a]) - f64::from(km[b])).abs()
}

fn stretch_at(net: RoadNet<'_>, road: usize, sample: usize) -> usize {
    let mut best = 0;
    let mut least = usize::MAX;
    for (n, s) in net.stretches().iter().enumerate().filter(|(_, s)| s.road == road) {
        let gap = s.from.saturating_sub(sample).max(sample.saturating_sub(s.to));
        if gap < least {
            least = gap;
            best = n;
        }
    }
    best
}

/// Somebody at a sample of a road who drives on in one direction, along a stretch.
#[derive(Clone, Copy)]
struct Traveller {
    road: usize,
    sample: usize,
    way: i32,
    stretch: usize,
    /// Kilometres by which the way ahead may be longer than the way back.
    slack: f64,
}

/// Real distances along the roads, for whoever writes the boards. A light view of a land, like `RoadNet`.
#[derive(Clone, Copy)]
pub struct Guide<'a> {
    pub net: RoadNet<'a>,
    table: &'a GuideTable,
}

impl<'a> Guide<'a> {
    pub fn new(land: &'a Land) -> Self {
        sign_book(land).guide
    }

    /// Real kilometres between two samples of a road.
    pub fn between(&self, road: usize, a: usize, b: usize) -> f64 {
        between(self.net.land, road, a, b)
    }

    /// The stretch that a sample of a road belongs to.
    pub fn stretch_at(&self, road: usize, sample: usize) -> usize {
        stretch_at(self.net, road, sample)
    }

    fn traveller(&self, road: usize, sample: usize, way: i32, arm: Option<usize>) -> Traveller {
        Traveller { road, sample, way, stretch: arm.unwrap_or_else(|| self.stretch_at(road, sample)), slack: if arm.is_none() { -0.01 } else { 0.01 } }
    }

    /// Real kilometres to a place for someone who drives on in the direction `way`, or Infinity when turning round is
    /// shorter. Give the stretch for someone who stands in a junction and is about to take it.
    pub fn ahead(&self, place: usize, road: usize, sample: usize, way: i32, arm: Option<usize>) -> f64 {
        self.along(place, self.traveller(road, sample, way, arm))
    }

    fn along(&self, place: usize, t: Traveller) -> f64 {
        let s = self.net.stretches()[t.stretch];
        let far = &self.table.far[place * self.net.nodes().len()..];
        let up = self.between(t.road, t.sample, s.to) + far[s.b];
        let down = self.between(t.road, t.sample, s.from) + far[s.a];
        let (mut on, mut back) = if t.way == 1 { (up, down) } else { (down, up) };
        if self.table.homes[place] == t.stretch {
            let p = &self.net.land.data.places[place];
            let direct = self.between(t.road, t.sample, p.sample);
            if (p.sample as i64 - t.sample as i64) * i64::from(t.way) > 0 {
                on = on.min(direct);
            } else {
                back = back.min(direct);
            }
        }
        if on <= back + t.slack { on } else { f64::INFINITY }
    }

    /// The next place of at least size `small` that is `least` real kilometres away or more, and how far it is.
    pub fn next(&self, road: usize, sample: usize, way: i32, least: f64, small: u32) -> Option<(&'a str, f64)> {
        let t = self.traveller(road, sample, way, None);
        let mut best = None;
        let mut near = f64::INFINITY;
        for (k, _) in self.table.sizes.iter().enumerate().filter(|(_, &size)| size >= small) {
            let km = self.along(k, t);
            if km >= least && km < near {
                near = km;
                best = Some(k);
            }
        }
        best.map(|k| (self.net.land.data.places[k].name.as_str(), near))
    }

    /// Up to `most` places ahead, near ones first: the next of at least size `small`, a larger one beyond it, and a famous
    /// goal. `least` is how many real kilometres away the first has to be.
    #[allow(clippy::too_many_arguments)]
    pub fn goals(&self, road: usize, sample: usize, way: i32, most: usize, least: f64, small: u32, luck: f64, arm: Option<usize>) -> Vec<Goal<'a>> {
        let t = self.traveller(road, sample, way, arm);
        let goal = |(place, p): (usize, &'a PlaceData)| {
            let km = self.along(place, t);
            (km >= least && km < f64::INFINITY).then(|| Goal { place, name: &p.name, km, size: self.table.sizes[place] })
        };
        let mut list: Vec<Goal> = self.net.land.data.places.iter().enumerate().filter_map(goal).collect();
        list.sort_by(|a, b| a.km.total_cmp(&b.km));
        let mut out: Vec<Goal> = Vec::with_capacity(most);
        let next = |out: &mut Vec<Goal<'a>>, size: u32, skip: usize| {
            if out.len() >= most {
                return;
            }
            let beyond = out.last().map_or(0.0, |g| g.km + 0.6);
            // The one after the first `skip`, or the last if there are fewer.
            let fit = list.iter().filter(|g| g.km > beyond && g.size >= size);
            out.extend(fit.take(skip + 1).last().copied());
        };
        next(&mut out, small, 0);
        if out.is_empty() {
            next(&mut out, 1, 0);
        }
        if most > 2 {
            next(&mut out, 2, 0);
        }
        next(&mut out, 4, usize::from(most > 2 && luck < 0.45));
        next(&mut out, 2, 0);
        if out.len() < most.min(2) {
            next(&mut out, 1, 0);
        }
        out
    }
}

/// One way out of a junction: the stretch it follows, from which sample and in which direction, and how it is shown on a board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    pub stretch: usize,
    pub road: usize,
    pub sample: usize,
    pub way: i32,
    pub arrow: i32,
    pub angle: f64,
}

/// `sample + by`, held inside a stretch of road.
fn held(sample: usize, by: i64, from: usize, to: usize) -> usize {
    (sample as i64 + by).max(from as i64).min(to as i64) as usize
}

/// The ways out of the junction at the end of a stretch, as someone who drives toward it sees them. Straight on comes first.
pub fn arms_at(net: RoadNet<'_>, stretch: usize, way: i32) -> Vec<Arm> {
    let (land, stretches) = (net.land, net.stretches());
    let s = stretches[stretch];
    let (node, end) = if way == 1 { (s.b, s.to) } else { (s.a, s.from) };
    let r = &land.roads[s.road];
    let before = held(end, -i64::from(way) * 7, s.from, s.to);
    let (hx, hz) = (r.x[end] - r.x[before], r.z[end] - r.z[before]);
    let mut arms: Vec<Arm> = net.nodes()[node]
        .iter()
        .filter(|&&e| e != stretch)
        .map(|&e| {
            let t = stretches[e];
            let (way, sample) = if t.a == node { (1, t.from) } else { (-1, t.to) };
            let q = &land.roads[t.road];
            let at = held(sample, i64::from(way) * 14, t.from, t.to);
            // Some roads start a little way from the one that they belong to, so only their own direction counts.
            let (dx, dz) = (q.x[at] - q.x[sample], q.z[at] - q.z[sample]);
            // The left of a heading is (z, -x).
            Arm { stretch: e, road: t.road, sample, way, angle: (dx * hz - dz * hx).atan2(dx * hx + dz * hz), arrow: 0 }
        })
        .collect();
    let mut through = 0;
    for k in 1..arms.len() {
        if arms[k].angle.abs() < arms[through].angle.abs() {
            through = k;
        }
    }
    let Some(ahead) = arms.get(through).map(|a| a.angle) else { return arms };
    let eighths = |angle: f64| (js_round(angle / FRAC_PI_4) as i32).clamp(-3, 3);
    let on = if ahead.abs() < 0.7 { 0 } else { eighths(ahead) };
    for (k, arm) in arms.iter_mut().enumerate() {
        // Ways that leave at a small angle still turn off from the one that goes straight on.
        arm.arrow = if k == through {
            on
        } else if arm.angle > ahead {
            eighths(arm.angle).max(on + 1)
        } else {
            eighths(arm.angle).min(on - 1)
        };
    }
    arms.sort_by_key(|a| (a.arrow.abs(), -a.arrow));
    arms
}

/// A bend of a road. Positive turns left for someone going toward higher samples. Hairpins in a flight are numbered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub from: usize,
    pub to: usize,
    pub turn: f64,
    /// Place in its flight and length of the flight, or 0.
    pub number: u32,
    pub of: u32,
}
pub const HAIRPIN_TURN: f64 = 2.25;

pub fn bends_of(r: &RoadLine) -> Vec<Bend> {
    let mut out: Vec<Bend> = Vec::new();
    let least = 0.013;
    let bend = |i: usize| f64::from(r.bend[i]);
    let mut i = 2;
    while i + 2 < r.count {
        if bend(i).abs() < least {
            i += 1;
            continue;
        }
        let way = js_sign(bend(i));
        let (mut turn, mut last, mut gap) = (0.0, i, 0);
        for k in i..r.count - 2 {
            if gap >= 3 {
                break;
            }
            if bend(k) * way >= least {
                turn += bend(k) * ROAD_STEP;
                last = k;
                gap = 0;
            } else {
                gap += 1;
            }
        }
        if turn.abs() > 0.75 && turn.abs() / ((last - i + 1) as f64 * ROAD_STEP) > 0.019 {
            out.push(Bend { from: i, to: last, turn, number: 0, of: 0 });
        }
        i = last + 1;
    }
    let tight: Vec<usize> = (0..out.len()).filter(|&n| out[n].turn.abs() > HAIRPIN_TURN && (RoadKind::Highway..=RoadKind::Rough).contains(&r.kind[out[n].from])).collect();
    // Neighbours less than 150 samples apart make a flight.
    let near: Vec<(usize, usize)> = tight.iter().map(|&n| (out[n].from, out[n].to)).collect();
    let mut a = 0;
    while a < tight.len() {
        let mut b = a;
        while b + 1 < tight.len() && near[b + 1].0 < near[b].1 + 150 {
            b += 1;
        }
        let flight = &tight[a..=b];
        let of = flight.len() as u32;
        if of > 2 {
            // They count from the bottom.
            let down = r.y[near[a].0] > r.y[near[b].0];
            for (n, &k) in (1..).zip(flight) {
                out[k].number = if down { of + 1 - n } else { n };
                out[k].of = of;
            }
        }
        a = b + 1;
    }
    out
}

/// Size of boards with directions, samples that they stand before a junction, samples between boards with distances, and
/// speed limits outside and inside towns.
struct RouteSize {
    wide: f64,
    tall: f64,
    before: usize,
    every: usize,
    pace: i32,
    town: i32,
}

const fn route(wide: f64, before: usize, every: usize, pace: i32, town: i32) -> RouteSize {
    RouteSize { wide, tall: wide / 2.0, before, every, pace, town }
}

/// Indexed by `RoadKind as usize`.
const ROUTE: [RouteSize; 6] =
    [route(6.4, 46, 330, 100, 80), route(5.2, 38, 300, 80, 60), route(3.4, 18, 420, 50, 40), route(2.8, 14, 420, 40, 30), route(2.1, 10, 460, 20, 20), route(1.6, 8, 600, 20, 20)];

/// Samples of the trunk road under the viaduct of the metro, whose piers fill the middle strip.
const VIADUCT: [i64; 2] = [60, 1020];
const ALL: [i64; 2] = [0, i64::MAX];

/// Roads of the whole country and of the state. The rest belong to the villages. Their milestones tell them apart.
const NATIONAL: [&str; 6] = ["trunk", "rohtang", "shimla", "kangra", "atal", "kinnaur"];
const STATE: [&str; 9] = ["parvati", "naggar", "kibber", "koksar", "sangla", "kalpa", "kasauli", "chail", "naina"];

/// What a board says, before anybody knows where it will stand.
#[derive(Clone)]
struct Draft {
    look: SignLook,
    tone: SignTone,
    mark: SignMark,
    rows: Vec<SignRow>,
    number: i32,
}

impl Draft {
    fn new(look: SignLook, tone: SignTone, rows: Vec<SignRow>) -> Self {
        Self { look, tone, mark: SignMark::None, rows, number: 0 }
    }

    fn marked(self, mark: SignMark) -> Self {
        Self { mark, ..self }
    }

    fn numbered(self, number: i32) -> Self {
        Self { number, ..self }
    }

    fn key(&self, wide: f64, tall: f64) -> String {
        let mut key = format!("{}|{}|{}|{}|{}|", self.look.name(), self.tone.name(), self.mark.name(), self.number, one_digit(wide / tall));
        for (n, row) in self.rows.iter().enumerate() {
            key.push_str(if n > 0 { "|" } else { "" });
            key.push_str(&row.text);
            key.push('~');
            if let Some(km) = row.km {
                let _ = write!(key, "{km}");
            }
            key.push('~');
            if let Some(arrow) = row.arrow {
                let _ = write!(key, "{arrow}");
            }
        }
        key
    }
}

/// `v.toFixed(1)`: halves go up, where Rust would go to the even digit.
fn one_digit(v: f64) -> String {
    let tenths = v * 10.0;
    if tenths.fract() == 0.5 { format!("{:.1}", tenths.ceil() / 10.0) } else { format!("{v:.1}") }
}

fn text(line: impl Into<String>) -> SignRow {
    SignRow { text: line.into(), km: None, arrow: None }
}

/// How a board stands: its width, height and lower edge.
type Shape = [f64; 3];

/// How far a board may be moved to find room, how many samples it keeps for itself on either side, and between which samples
/// it has to stay.
#[derive(Clone, Copy)]
struct Room {
    slack: i64,
    keep: i64,
    between: [i64; 2],
}

const fn room(slack: i64, keep: i64) -> Room {
    Room { slack, keep, between: ALL }
}

/// Puts up the boards of one road.
struct Painter<'a> {
    land: &'a Land,
    guide: Guide<'a>,
    l: usize,
    r: &'a RoadLine,
    /// Samples that are taken, for those who drive up and those who drive down.
    busy: [Vec<bool>; 2],
    out: Vec<Sign>,
}

fn direction(way: i32) -> usize {
    usize::from(way != 1)
}

/// Whether a line of poles may stand near a sample.
fn by_a_pole(i: i64) -> bool {
    (3..=5).contains(&(i % 9))
}

impl Painter<'_> {
    fn mark(&mut self, i: usize, way: i32, keep: i64) {
        let to = (i + keep as usize + 1).min(self.r.count);
        self.busy[direction(way)][i.saturating_sub(keep as usize)..to].fill(true);
    }

    fn open(&self, i: i64, reach: i64) -> bool {
        i >= 5 && i <= self.r.count as i64 - 6 && self.r.open(i - reach, i + reach)
    }

    /// The sample if a board may stand there at all: in the open, inside its limits, and not taken.
    fn free(&self, i: i64, reach: i64, way: i32, between: [i64; 2]) -> Option<usize> {
        (i >= between[0] && i <= between[1] && self.open(i, reach) && !self.busy[direction(way)][i as usize]).then_some(i as usize)
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, draft: Draft, i: usize, way: i32, aside: f64, [wide, tall, up]: Shape, struts: Vec<Strut>, solid: bool) {
        let r = self.r;
        let Xz { x, z } = beside_road(r, i, aside);
        let key = draft.key(wide, tall);
        let Draft { look, tone, mark, rows, number } = draft;
        let way_ = f64::from(way);
        self.out.push(Sign {
            look,
            tone,
            mark,
            rows,
            number,
            x,
            y: r.y[i],
            z,
            fx: -f64::from(r.hx[i]) * way_,
            fz: -f64::from(r.hz[i]) * way_,
            up,
            wide,
            tall,
            struts,
            solid,
            key,
            road: self.l,
            sample: i,
            way,
        });
    }

    /// Puts up a board at the left of the traffic, at the first free place near the one wanted. Its words may depend on where
    /// that is.
    fn stand(&mut self, draft: impl Fn(usize) -> Draft, wanted: i64, way: i32, [wide, tall, low]: Shape, room: Room) -> bool {
        let (land, l, r) = (self.land, self.l, self.r);
        let w = f64::from(way);
        for k in 0..=room.slack * 2 {
            // The place itself, then turn about before it and after it.
            let i = wanted - i64::from(way) * if k % 2 == 1 { (k + 1) / 2 } else { -k / 2 };
            let Some(i) = self.free(i, 2, way, room.between) else { continue };
            let drift = f64::from(r.drift[i]);
            if by_a_pole(i as i64) || f64::from(r.lay[i]) * w > 0.05 || drift > 2.6 {
                continue;
            }
            let kind = r.kind[i];
            let (paved, level) = (f64::from(r.paved[i]), f64::from(r.level[i]));
            let off = if kind.divided() {
                level + wide / 2.0 - if kind == RoadKind::Expressway { 0.4 } else { 0.9 }
            } else {
                (paved + wide / 2.0 + if kind >= RoadKind::Rough { 0.3 } else { 0.5 }).max(level - 0.35)
            };
            let Xz { x, z } = beside_road(r, i, w * off);
            let fall = r.fall(way)[i];
            // Feet need ground under them, and no board may be swallowed by a wall of rock.
            if wide > 1.5 && off + wide / 2.0 > level + 0.9 && !(-4.0..=3.0).contains(&fall) {
                continue;
            }
            if in_the_way(land, x, z, l, i, wide / 2.0 + 0.9) || sites_of(land).taken(x, z, wide / 2.0 - 1.0) {
                continue;
            }
            if wide > 1.35 && !kind.divided() && (row_home(land, l, plot_at(i - 1), way).is_some() || row_home(land, l, plot_at(i + 1), way).is_some()) {
                continue;
            }
            let up = low + (drift - 0.4).max(0.0);
            let thick = if wide > 4.0 {
                0.09
            } else if wide > 2.0 {
                0.055
            } else {
                0.038
            };
            let post = |at: f64| [at, (up + tall - 1.24) / 2.0, -0.03 - thick, thick, (up + tall + 1.16) / 2.0, thick];
            let struts = if wide > 1.5 { vec![post(-wide * 0.34), post(wide * 0.34)] } else { vec![post(0.0)] };
            self.push(draft(i), i, way, w * off, [wide, tall, up], struts, wide > 2.0);
            self.mark(i, way, room.keep);
            return true;
        }
        false
    }

    /// Panels on a frame above the lanes of one direction.
    fn gantry(&mut self, drafts: impl Fn(usize) -> Vec<Draft>, wanted: i64, way: i32, between: [i64; 2]) -> bool {
        let (land, l, r) = (self.land, self.l, self.r);
        let w = f64::from(way);
        for k in 0..14 {
            let Some(i) = self.free(wanted - i64::from(way) * k, 3, way, between) else { continue };
            let under = l == 0 && i as i64 > VIADUCT[0] && (i as i64) < VIADUCT[1];
            if !(2..=7).contains(&(i % 9)) || !r.kind[i].divided() || under {
                continue;
            }
            let paved = f64::from(r.paved[i]);
            let roomy = paved > 13.0;
            let (inner, outer, middle) = (if roomy { 1.0 } else { 0.55 }, paved + 1.5, (f64::from(r.median[i]) + paved) / 2.0);
            let (foot, over) = (beside_road(r, i, w * outer), beside_road(r, i, w * middle));
            if in_the_way(land, foot.x, foot.z, l, i, 1.0) || in_the_way(land, over.x, over.z, l, i, 7.0) || sites_of(land).taken(foot.x, foot.z, 0.0) {
                continue;
            }
            let panels = drafts(i);
            let several = panels.len() > 1;
            let wide = match (several, roomy) {
                (true, true) => 6.2,
                (true, false) => 4.3,
                (false, true) => 8.4,
                (false, false) => 6.6,
            };
            let (tall, up) = (wide / 2.0, 5.9);
            let (across, reach) = ((2.0 * middle - outer - inner) / 2.0, (outer - inner) / 2.0);
            let leg = |x: f64| [x, (up + tall - 1.0) / 2.0, -0.32, 0.17, (up + tall + 1.0) / 2.0, 0.17];
            let frame = [leg(middle - outer), leg(middle - inner), [across, up + tall * 0.72, -0.32, reach, 0.13, 0.13], [across, up + tall * 0.2, -0.32, reach, 0.1, 0.1]];
            for (n, draft) in panels.into_iter().enumerate() {
                let shift = if several { (if n == 0 { -1.0 } else { 1.0 }) * (wide / 2.0 + 0.15) } else { 0.0 };
                let struts = if n > 0 { Vec::new() } else { frame.map(|[x, y, z, hx, hy, hz]| [x - shift, y, z, hx, hy, hz]).to_vec() };
                // Right of the reader is toward the middle of the road.
                self.push(draft, i, way, w * (middle - shift), [wide, tall, up], struts, n == 0);
            }
            self.mark(i, way, 6);
            return true;
        }
        false
    }

    /// Boards before the junctions at both ends of a stretch.
    fn directions(&mut self, n: usize, tone: SignTone) {
        let (land, guide, l, r) = (self.land, self.guide, self.l, self.r);
        let s = guide.net.stretches()[n];
        for way in [1, -1] {
            let w = i64::from(way);
            let end = if way == 1 { s.to } else { s.from };
            let arms = arms_at(guide.net, n, way);
            if arms.len() < 2 {
                continue;
            }
            let kind = r.kind[held(end, -w * 12, 0, r.count - 1)];
            let size = &ROUTE[kind as usize];
            // Where each way leads, with distances from the board.
            let groups = |i: usize, each: usize| -> Vec<Vec<SignRow>> {
                let more = guide.between(l, i, end);
                let lead = |arm: &Arm| {
                    let goals = guide.goals(arm.road, arm.sample, arm.way, each, 0.2, 1, 1.0, Some(arm.stretch));
                    if goals.is_empty() {
                        // Side roads without a place on them go by their own name. Loose ends go without.
                        let name = &land.data.roads[arm.road].name;
                        return if name.encode_utf16().count() > 20 { Vec::new() } else { vec![SignRow { arrow: Some(arm.arrow), ..text(name) }] };
                    }
                    goals.iter().map(|g| SignRow { text: g.name.to_owned(), km: Some(rounded(g.km + more)), arrow: Some(arm.arrow) }).collect()
                };
                arms.iter().map(lead).collect()
            };
            let board = |tone: SignTone, i: usize, each: usize, most: usize| Draft::new(SignLook::Route, tone, groups(i, each).into_iter().flatten().take(most).collect());
            let before = size.before.min(((s.to - s.from) as f64 * 0.45) as usize);
            let at = end as i64 - w * before as i64;
            let each = if arms.len() > 2 { 1 } else { 2 };
            // They stand between this junction and the one before.
            let (from, to) = (s.from as i64, s.to as i64);
            let between = if way == 1 { [from + 2, to - 5] } else { [from + 5, to - 2] };
            if groups(at as usize, each).iter().all(Vec::is_empty) {
                continue;
            }
            let words = |i: usize| board(tone, i, each, 4);
            let near = |slack: i64, keep: i64| Room { slack, keep, between };
            if kind.divided() {
                let panels = |i: usize| {
                    let mut groups = groups(i, 2).into_iter();
                    let main = Draft::new(SignLook::Route, SignTone::Green, groups.next().unwrap_or_default());
                    let side = Draft::new(SignLook::Route, SignTone::Green, groups.flatten().take(3).collect());
                    if side.rows.is_empty() {
                        vec![main]
                    } else if arms[1].arrow > arms[0].arrow {
                        vec![side, main]
                    } else {
                        vec![main, side]
                    }
                };
                if !self.gantry(panels, at, way, between) {
                    self.stand(words, at, way, [size.wide, size.tall, 2.3], near(9, 4));
                }
                if s.to - s.from > before * 3 {
                    let early = if kind == RoadKind::Expressway { 62 } else { 48 };
                    self.stand(|i| board(SignTone::Blue, i, 1, 3), at - w * early, way, [size.wide, size.tall, 2.3], near(8, 4));
                }
                continue;
            }
            let tall = size.tall * if arms.len() > 2 { 1.25 } else { 1.0 };
            if !self.stand(words, at, way, [size.wide, tall, if kind >= RoadKind::Rough { 1.25 } else { 1.6 }], near(8, 4)) {
                // A small one fits where there are houses or cliffs.
                let at = end as i64 - w * (before as i64 - 2).max(6);
                self.stand(|i| board(tone, i, 1, 3), at, way, [1.3, 0.8, 1.7], near(8, 2));
            }
        }
    }

    /// Tunnels have names, and it is good to know how long they are.
    fn tunnels(&mut self) {
        let (land, r) = (self.land, self.r);
        let tunnels = tunnels_of(std::slice::from_ref(r));
        for (n, &OpenTunnel { from, to, .. }) in tunnels.iter().enumerate() {
            let away = |p: &PlaceData| (p.x - r.x[from]).hypot(p.z - r.z[from]);
            let mut near: Option<&PlaceData> = None;
            for p in land.data.places.iter().filter(|p| !matches!(p.kind, PlaceKind::Sight | PlaceKind::Pass)) {
                if near.is_none_or(|q| away(p) < away(q)) {
                    near = Some(p);
                }
            }
            let name = match near {
                _ if r.id == "atal" => "Atal Tunnel".to_owned(),
                Some(p) if tunnels.len() > 1 => format!("{} Tunnel {}", p.name, n + 1),
                Some(p) => format!("{} Tunnel", p.name),
                None => "Tunnel".to_owned(),
            };
            let km = js_round(self.guide.between(self.l, from, to) * 10.0) / 10.0;
            let divided = r.kind[from].divided();
            let wide = if divided { 3.6 } else { 2.6 };
            for way in [1, -1] {
                let draft = Draft::new(SignLook::Tunnel, SignTone::Blue, vec![SignRow { km: Some(km), ..text(name.as_str()) }]);
                let at = if way == 1 { from } else { to } as i64 - i64::from(way) * if divided { 30 } else { 17 };
                self.stand(|_| draft.clone(), at, way, [wide, wide / 2.0, 1.8], room(10, 4));
            }
        }
    }

    /// Passes and sights are named where they are, and towns where their houses begin.
    fn names(&mut self) {
        let (land, l, r) = (self.land, self.l, self.r);
        let places = &land.data.places;
        for p in places.iter().filter(|p| p.road == l && matches!(p.kind, PlaceKind::Pass | PlaceKind::Sight)) {
            for way in [1, -1] {
                let at = held(p.sample, -i64::from(way) * 3, 9, r.count - 10);
                let wide = if r.kind[at] >= RoadKind::Track { 2.0 } else { 2.8 };
                let draft = Draft::new(SignLook::Summit, SignTone::Yellow, vec![text(p.name.as_str())]).numbered(altitude(r.y[p.sample]));
                self.stand(|_| draft.clone(), at as i64, way, [wide, wide * 0.58, 1.05], room(14, 4));
            }
        }
        // The place whose houses these are. Large ones reach farther.
        let town_at = |i: usize| {
            let (mut near, mut least) = (&places[0], f64::INFINITY);
            for p in places {
                let far = (p.x - r.x[i]).hypot(p.z - r.z[i]);
                let d = match p.kind {
                    PlaceKind::Sight | PlaceKind::Pass => f64::INFINITY,
                    PlaceKind::City => far / 3.0,
                    PlaceKind::Town => far / 1.7,
                    PlaceKind::Village => far,
                };
                if d < least {
                    least = d;
                    near = p;
                }
            }
            near
        };
        for way in [1, -1] {
            let w = i64::from(way);
            let (mut inside, mut left, mut last) = (false, -1000, "");
            let mut i = if way == 1 { 6 } else { r.count as i64 - 7 };
            while i > 5 && i < r.count as i64 - 6 {
                let k = i as usize;
                let here = i;
                i += w * 3;
                let town = land.settled(r.x[k], r.z[k]);
                if inside && town < -0.12 {
                    inside = false;
                    left = here;
                }
                if town < 0.04 {
                    continue;
                }
                let near = town_at(k);
                // Some towns run into the next one, and ragged edges are not another town.
                if near.name == last && (inside || (here - left).abs() < 160) {
                    continue;
                }
                inside = true;
                last = &near.name;
                let kind = r.kind[k];
                let wide = if kind.divided() {
                    4.2
                } else if kind >= RoadKind::Rough {
                    1.9
                } else {
                    2.5
                };
                let tone = if near.kind == PlaceKind::Village { SignTone::White } else { SignTone::Blue };
                let draft = Draft::new(SignLook::Place, tone, vec![text(near.name.as_str())]).numbered(altitude(land.roads[near.road].y[near.sample]));
                self.stand(|_| draft.clone(), here, way, [wide, wide / 2.0, if kind.divided() { 2.1 } else { 1.5 }], room(10, 4));
                self.limit(ROUTE[kind as usize].town, here + w * 8, way, 6);
                if !kind.divided() && hash2(k as i32, l as i32, 902) < 0.6 {
                    self.warn(SignMark::School, here + w * 26, way, room(6, 2), 0);
                }
            }
        }
    }

    fn limit(&mut self, pace: i32, at: i64, way: i32, slack: i64) {
        self.stand(|_| Draft::new(SignLook::Limit, SignTone::White, Vec::new()).numbered(pace), at, way, [0.9, 0.9, 1.9], room(slack, 2));
    }

    fn warn(&mut self, mark: SignMark, at: i64, way: i32, room: Room, number: i32) {
        self.stand(|_| Draft::new(SignLook::Warning, SignTone::White, Vec::new()).marked(mark).numbered(number), at, way, [1.0, 0.9, 1.8], room);
    }

    /// A board with distances near a sample, where there is anything to tell.
    fn tell(&mut self, at: i64, way: i32, slack: i64, tone: SignTone) {
        let (guide, l, r) = (self.guide, self.l, self.r);
        if at < 12 || at > r.count as i64 - 13 {
            return;
        }
        let kind = r.kind[at as usize];
        let size = &ROUTE[kind as usize];
        let line = l as i32 * 2 + way;
        let luck = hash2(at as i32, line, 903);
        let (least, small) = if kind.divided() { (4.0, 2) } else { (1.5, 1) };
        let draft = |i: usize| {
            let goals = guide.goals(l, i, way, 3, least, small, luck, None);
            Draft::new(SignLook::Route, tone, goals.iter().map(|g| SignRow { km: Some(rounded(g.km)), ..text(g.name) }).collect())
        };
        if draft(at as usize).rows.is_empty() {
            return;
        }
        if kind.divided() && hash2(at as i32, line, 904) < 0.62 && self.gantry(|i| vec![draft(i)], at, way, ALL) {
            return;
        }
        let low = if kind.divided() {
            2.3
        } else if kind >= RoadKind::Rough {
            1.25
        } else {
            1.6
        };
        self.stand(draft, at, way, [size.wide, size.tall, low], room(slack, 4));
    }

    /// Distances, after every junction and now and then on the way.
    fn distances(&mut self, tone: SignTone) {
        let (guide, l, r) = (self.guide, self.l, self.r);
        for way in [1, -1] {
            for s in guide.net.stretches().iter().filter(|s| s.road == l && s.to - s.from > 70) {
                let start = if way == 1 { s.from } else { s.to };
                self.tell(start as i64 + i64::from(way) * if r.kind[start].divided() { 40 } else { 22 }, way, 8, tone);
            }
            let mut i = 0;
            while i < r.count {
                let every = ROUTE[r.kind[i] as usize].every;
                let on = ((0.35 + hash2(i as i32, l as i32 * 2 + way, 905) * 0.4) * every as f64).floor();
                self.tell(i as i64 + on as i64, way, 14, tone);
                i += every;
            }
        }
    }

    /// Bends, for those who come from a straighter piece of road.
    fn bends(&mut self) {
        let r = self.r;
        let bends = bends_of(r);
        for way in [1, -1] {
            let w = i64::from(way);
            let (mut last, mut heard) = (-1000, -1000);
            for k in 0..bends.len() {
                let b = bends[if way == 1 { k } else { bends.len() - 1 - k }];
                let (entry, exit) = if way == 1 { (b.from as i64, b.to as i64) } else { (b.to as i64, b.from as i64) };
                let kind = r.kind[entry as usize];
                let free = (entry - last).abs();
                last = exit;
                if kind.divided() || kind > RoadKind::Rough {
                    continue;
                }
                let turn = if b.turn * f64::from(way) > 0.0 { SignMark::Left } else { SignMark::Right };
                let early = match kind {
                    RoadKind::Highway => 14,
                    RoadKind::Hill => 10,
                    _ => 7,
                };
                let at = entry - w * early;
                let hairpin = |rows: Vec<SignRow>| Draft::new(SignLook::Hairpin, SignTone::Yellow, rows).marked(turn);
                if b.number > 0 {
                    self.stand(|_| hairpin(vec![text(format!("{}/{}", b.number, b.of))]), at, way, [1.1, 1.5, 1.45], room(7, 3));
                } else if b.turn.abs() > HAIRPIN_TURN {
                    self.stand(|_| hairpin(Vec::new()), at, way, [1.1, 1.1, 1.6], room(7, 3));
                } else if free > 22 && b.turn.abs() > 0.95 {
                    self.warn(turn, at, way, room(6, 3), 0);
                }
                // The hill on the inside of a bend hides whoever comes the other way.
                let mid = (b.from + b.to) / 2;
                let hidden = f64::from(r.fall(if b.turn > 0.0 { 1 } else { -1 })[mid]) < -2.4;
                let horn = |_| Draft::new(SignLook::Notice, SignTone::Yellow, vec![text("Sound horn")]).marked(SignMark::Horn);
                if hidden && (entry - heard).abs() > 210 && self.stand(horn, entry - w * 5, way, [1.3, 0.8, 1.5], room(4, 3)) {
                    heard = entry;
                }
            }
        }
    }

    /// What the slope, the hillside and the bridges ask for.
    fn warnings(&mut self) {
        let (land, l, r) = (self.land, self.l, self.r);
        for way in [1, -1] {
            let w = i64::from(way);
            let climb = |i: usize, over: i64| (r.y[held(i, w * over, 0, r.count - 1)] - r.y[i]) / (over as f64 * ROAD_STEP);
            let falls = r.fall(way);
            let line = l as i32 * 2 + way;
            // Samples until the next board of each sort may come.
            let (mut steep, mut gear, mut rocks, mut limit, mut words) = (0, 0, 0, 0, 60);
            let mut next = if way == 1 { 12 } else { r.count as i64 - 13 };
            while next > 11 && next < r.count as i64 - 12 {
                let at = next;
                let i = at as usize;
                next += w;
                let off = |by: i64| (at + w * by) as usize;
                let kind = r.kind[i];
                (steep, gear, rocks, limit, words) = (steep - 1, gear - 1, rocks - 1, limit - 1, words - 1);
                if kind > RoadKind::Rough {
                    continue;
                }
                let town = if i % 6 == 0 || limit < 0 { land.settled(r.x[i], r.z[i]) } else { -2.0 };
                if r.kind[off(-1)] != kind || limit < 0 {
                    limit = 520;
                    let size = &ROUTE[kind as usize];
                    self.limit(if town > 0.0 { size.town } else { size.pace }, at + w * 6, way, 8);
                }
                if kind.divided() {
                    continue;
                }
                if r.built[off(10)] == Built::Bridge && r.built[off(9)] != Built::Bridge {
                    self.warn(SignMark::Bridge, at, way, room(5, 3), 0);
                }
                if i % 6 != 0 {
                    continue;
                }
                let n = i as i32;
                let slope = climb(i, 44);
                if gear < 0 && slope < -0.06 && climb(i, 190) < -0.052 {
                    gear = 620;
                    let draft = |_| Draft::new(SignLook::Notice, SignTone::Yellow, vec![text("Use low gear"), text("Long way down")]);
                    self.stand(draft, at, way, [2.2, 1.1, 1.4], room(12, 4));
                } else if steep < 0 && slope.abs() > 0.078 {
                    steep = 230;
                    self.warn(if slope < 0.0 { SignMark::SteepDown } else { SignMark::SteepUp }, at, way, room(8, 3), js_round(slope.abs() * 100.0) as i32);
                }
                if rocks < 0 && falls[i] < -6.5 && falls[off(8)] < -6.5 {
                    rocks = 190 + (hash2(n, l as i32, 907) * 160.0) as i32;
                    self.warn(SignMark::Rocks, at, way, room(8, 3), 0);
                }
                if words < 0 {
                    words = 250 + (hash2(n, line, 908) * 260.0) as i32;
                    let lines = SAFETY[(hash2(n, line, 909) * SAFETY.len() as f64) as usize];
                    self.stand(|_| Draft::new(SignLook::Notice, SignTone::Yellow, lines.map(text).to_vec()), at, way, [2.4, 1.2, 1.3], room(14, 4));
                }
                if town > -0.8 && hash2(n, line, 910) < 0.012 {
                    self.warn(SignMark::Cattle, at, way, room(5, 3), 0);
                }
            }
        }
    }

    /// Milestones for every real kilometre, where they are not too close together.
    fn milestones(&mut self, top: SignTone, small: u32) {
        let (land, guide, l, r) = (self.land, self.guide, self.l, self.r);
        for way in [1, -1] {
            let w = f64::from(way);
            let mut last = -1000;
            for i in 14..r.count.saturating_sub(18) {
                if r.km[i].floor() == r.km[i - 1].floor() || i as i64 - last < 16 {
                    continue;
                }
                for at in i..i + 4 {
                    let aside = w * if r.kind[at].divided() { f64::from(r.level[at]) - 0.7 } else { f64::from(r.paved[at]) + 0.62 };
                    let Xz { x, z } = beside_road(r, at, aside);
                    if self.free(at as i64, 1, way, ALL).is_none()
                        || by_a_pole(at as i64)
                        || r.drift[at] > 0.5
                        || f64::from(r.lay[at]) * w > 0.05
                        || in_the_way(land, x, z, l, at, 1.2)
                    {
                        continue;
                    }
                    let Some((name, km)) = guide.next(l, at, way, 0.5, small).or_else(|| guide.next(l, at, way, 0.5, 1)) else { break };
                    let draft = Draft::new(SignLook::Stone, top, vec![SignRow { km: Some(rounded(km)), ..text(name) }]).numbered(r.km[i].floor() as i32);
                    self.push(draft, at, way, aside, [0.62, 0.95, 0.0], Vec::new(), true);
                    last = i as i64;
                    break;
                }
            }
        }
    }
}

fn rounded(km: f64) -> f64 {
    js_round(km).max(1.0)
}

fn altitude(y: f64) -> i32 {
    js_round(y * REAL_HEIGHT) as i32
}

/// Finds every board of one road.
fn signs_on(land: &Land, guide: Guide<'_>, l: usize) -> Vec<Sign> {
    let r = &land.roads[l];
    let id = r.id.as_str();
    let (tone, top, small) = if NATIONAL.contains(&id) {
        (SignTone::Green, SignTone::Yellow, 2)
    } else if STATE.contains(&id) {
        (SignTone::Blue, SignTone::Green, 2)
    } else {
        (SignTone::White, SignTone::Orange, 1)
    };
    let mut p = Painter { land, guide, l, r, busy: [vec![false; r.count], vec![false; r.count]], out: Vec::new() };
    // Junctions come first, because a wrong turn costs the most.
    for (n, s) in guide.net.stretches().iter().enumerate() {
        if s.road == l && s.to - s.from >= 12 {
            p.directions(n, tone);
        }
    }
    p.tunnels();
    p.names();
    p.distances(tone);
    p.bends();
    p.warnings();
    p.milestones(top, small);
    p.out
}

const CELL: f64 = 128.0;
/// Metres that a sign may stand from the middle of its road.
const ASIDE: f64 = 26.0;

struct RoadSigns {
    all: Vec<Sign>,
    cells: Cells,
}

/// What `Land` keeps for its signs: every road's list is made when somebody first asks for it.
pub struct SignStore {
    guide: GuideTable,
    made: Vec<OnceLock<RoadSigns>>,
}

/// Every sign of the world, found road by road as they are asked for. A light view of a land, like `RoadNet`. The signs of
/// a long road take some milliseconds to find, and those who ask at the same moment wait, so ask for all roads early: `on`
/// may be called from many threads at once.
#[derive(Clone, Copy)]
pub struct SignBook<'a> {
    pub guide: Guide<'a>,
    store: &'a SignStore,
}

impl<'a> SignBook<'a> {
    fn made(&self, road: usize) -> &'a RoadSigns {
        self.store.made[road].get_or_init(|| {
            let all = signs_on(self.guide.net.land, self.guide, road);
            RoadSigns { cells: Cells::new(CELL, all.iter().map(|s| (s.x, s.z))), all }
        })
    }

    pub fn on(&self, road: usize) -> &'a [Sign] {
        &self.made(road).all
    }

    /// Signs whose foot stands in a rectangle, in an order that does not depend on what was asked for before.
    pub fn within(&self, x0: f64, z0: f64, x1: f64, z1: f64) -> Vec<&'a Sign> {
        let mut out = Vec::new();
        with_pieces(|pieces| {
            self.guide.net.land.road_index.within(x0 - ASIDE, z0 - ASIDE, x1 + ASIDE, z1 + ASIDE, pieces);
            // Pieces come road by road.
            pieces.dedup_by_key(|p| line_of(*p));
            for &piece in &*pieces {
                let road = self.made(line_of(piece));
                out.extend(road.cells.touched(x0, z0, x1, z1).map(|n| &road.all[n]).filter(|s| s.x >= x0 && s.x < x1 && s.z >= z0 && s.z < z1));
            }
        });
        out.sort_by(|a, b| (a.road, a.sample, a.way).cmp(&(b.road, b.sample, b.way)).then(a.x.total_cmp(&b.x)));
        out
    }
}

/// The signs of a land, and distances along its roads.
pub fn sign_book(land: &Land) -> SignBook<'_> {
    let net = RoadNet::new(land);
    let store = land.signs.get_or_init(|| SignStore { guide: GuideTable::new(net), made: land.roads.iter().map(|_| OnceLock::new()).collect() });
    SignBook { guide: Guide { net, table: &store.guide }, store }
}

/// Boxes that stand in for milestones and the posts of large boards in physics. They are added to `out`.
pub fn sign_solids(signs: &[&Sign], name: &str, out: &mut Vec<BoxProp>) {
    const STONE: [Strut; 1] = [[0.0, 0.3, 0.0, 0.26, 0.55, 0.13]];
    for (n, s) in signs.iter().enumerate().filter(|(_, s)| s.solid) {
        let parts = if s.look == SignLook::Stone { &STONE[..] } else { &s.struts };
        out.extend(parts.iter().enumerate().map(|(k, &[x, y, z, hx, hy, hz])| BoxProp {
            id: format!("{name},b{n}.{k}"),
            surface: Surface::Rock,
            half: Vec3::new(hx, hy, hz),
            pitch: 0.0,
            facing: Some(Xz::new(s.fx, s.fz)),
            position: Vec3::new(s.x + s.fz * x + s.fx * z, s.y + y, s.z - s.fx * x + s.fz * z),
        }));
    }
}
