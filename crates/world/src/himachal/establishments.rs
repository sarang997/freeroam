//! Places beside the road that people run and others stop at. Everything here is worked out from the map and never changes:
//! what a place is, when it is open, where vehicles park and what stands where. Who is there right now is up to `sim`, and
//! what it looks like is up to `scenery`.
//!
//! A place is laid out in metres of its own: `u` runs along the road the way the traffic on its side drives, `v` out of its
//! front toward the road, and `turn` is the direction something faces, from `v` toward `u`.
//!
//! To add another kind, say a petrol pump: give it a name in [`EstablishmentKind`], its habits in [`EstablishmentKind::habits`],
//! a function that lays it out, and a line in `PLACES`. Traffic, visitors, lamps and sounds follow from the layout.
use super::land::Land;
use super::pack::ROAD_STEP;
use super::sites::{sites_of, Site};
use crate::surfaces::Surface;
use crate::types::{BoxProp, Vec3, Xz};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EstablishmentKind {
    /// A shack with a kettle and two benches.
    ChaiStall,
    /// Tandoor, veranda and rope cots.
    Dhaba,
    /// A long hall with room for lorries and buses.
    Restaurant,
    /// A kitchen beside the road and a deck above the river across it.
    Riverside,
}

/// What a place has to offer. Nothing asks yet, but a player who gets out will.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    Chai,
    Food,
    Rest,
    Water,
    /// Lorries and buses find room.
    LorryParking,
}

/// How a kind of place lives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habits {
    /// Hours of the day. A place that closes after midnight has more than 24 here.
    pub opens: f64,
    pub closes: f64,
    pub services: &'static [Service],
    /// How strongly it draws visitors at breakfast, at noon, before sunset and late, from 0 to 1.
    pub draw: [f64; 4],
    /// How much each of these fancies it: buses, lorries, jeeps, cars, pickups, bikes.
    pub appeal: [f64; 6],
}

impl EstablishmentKind {
    pub const ALL: [Self; 4] = [Self::ChaiStall, Self::Dhaba, Self::Restaurant, Self::Riverside];

    pub const fn habits(self) -> Habits {
        use Service::{Chai, Food, LorryParking, Rest, Water};
        match self {
            Self::ChaiStall => Habits { opens: 5.5, closes: 20.5, services: &[Chai, Water], draw: [1.0, 0.45, 0.8, 0.1], appeal: [0.0, 0.5, 0.8, 0.6, 0.9, 1.0] },
            Self::Dhaba => Habits { opens: 6.0, closes: 22.5, services: &[Chai, Food, Rest, Water], draw: [0.7, 1.0, 0.75, 0.45], appeal: [0.0, 0.8, 0.9, 0.8, 0.9, 0.7] },
            Self::Restaurant => Habits { opens: 5.0, closes: 26.5, services: &[Chai, Food, Rest, Water, LorryParking], draw: [0.7, 1.0, 0.8, 0.7], appeal: [1.0, 1.0, 0.6, 0.7, 0.8, 0.4] },
            Self::Riverside => Habits { opens: 7.5, closes: 22.0, services: &[Chai, Food, Water], draw: [0.45, 0.8, 1.0, 0.4], appeal: [0.0, 0.1, 1.0, 1.0, 0.3, 0.9] },
        }
    }
}

use super::parking::ParkingSpace;

/// What somebody can do at a nook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NookUse {
    /// Sits down, at a height above the floor.
    Seat,
    /// Tends the stove.
    Cook,
    /// Picks up what is ready, or waits for orders.
    Serve,
    /// Looks at the hills.
    Look,
    /// Has a glass of tea on their feet.
    Stand,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nook {
    pub use_: NookUse,
    pub u: f64,
    pub v: f64,
    pub up: f64,
    pub turn: f64,
    /// Height of the seat above the floor, or 0.
    pub seat: f64,
    /// Which seats belong together.
    pub table: u8,
    /// Rain does not reach it.
    pub covered: bool,
    /// Where somebody leaves the aisle to get there.
    pub from: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Furniture {
    Table,
    Bench,
    Chair,
    /// A charpai, a cot of rope that drivers rest on.
    Cot,
    Umbrella,
    /// Gas stove with a kettle and pans on it.
    Stove,
    Tandoor,
    Crates,
    Drum,
    Gas,
    Basin,
    Cooler,
    Pots,
    Bin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Furnishing {
    pub what: Furniture,
    pub u: f64,
    pub v: f64,
    pub up: f64,
    pub turn: f64,
    /// Chooses its colour, 0 to 1.
    pub luck: f64,
}

/// A floor on posts above falling ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deck {
    pub u: [f64; 2],
    pub v: [f64; 2],
    pub up: f64,
    /// Where people cross the road to it, and how wide the way in is.
    pub gate: f64,
    pub gate_wide: f64,
    /// Where they walk along it.
    pub aisle: f64,
}

/// One place, with everything that stays the same about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Establishment {
    /// The same in every game: made of its road and its place on it.
    pub id: u32,
    pub kind: EstablishmentKind,
    pub name: &'static str,
    /// Its painted board, by number.
    pub board: usize,
    /// Its middle on the ground, and the direction of its front.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub road: usize,
    pub sample: usize,
    pub side: i32,
    /// From the middle of the road to its own middle, and to the edge of the tarmac.
    pub aside: f64,
    pub paved: f64,
    pub seed: i32,
    /// How much the road climbs along `u`, and how high the floor of the house is, to be clear of the ground at both ends.
    pub grade: f64,
    pub floor: f64,
    /// The house: its sides along `u`, and its back and front along `v`.
    pub house: [[f64; 2]; 2],
    /// How far its roof reaches out in front.
    pub porch: f64,
    /// Where people walk to and fro, clear of tables and vehicles.
    pub aisle: f64,
    pub deck: Option<Deck>,
    pub spaces: Vec<ParkingSpace>,
    /// Back wall of each bay, in site coordinates [u, ground, v, width].
    pub parking_walls: Vec<[f64; 4]>,
    pub nooks: Vec<Nook>,
    pub furniture: Vec<Furnishing>,
    /// Lamps that hang over tables and stoves: u, up, v.
    pub lamps: Vec<[f64; 3]>,
    /// Where smoke and steam come from: u, up, v.
    pub chimney: [f64; 3],
    pub kettle: [f64; 3],
}

impl Establishment {
    /// Where a place of its layout is in the world. `up` is above its ground.
    pub fn world(&self, u: f64, up: f64, v: f64) -> Vec3 {
        Vec3::new(self.x + self.hz * u + self.hx * v, self.y + up, self.z - self.hx * u + self.hz * v)
    }

    /// How high somebody stands at a place of its layout: on the ground, which climbs with the road, on the floor of the
    /// house, or on the deck.
    pub fn stand(&self, u: f64, v: f64) -> f64 {
        let ground = self.grade * u;
        if let Some(d) = self.deck.filter(|d| v > d.v[0] - 0.6) {
            return ground + (d.up - ground) * ((v - d.v[0] + 0.6) / 0.6).min(1.0);
        }
        let [[u0, u1], [_, front]] = self.house;
        if u < u0 || u > u1 {
            return ground;
        }
        ground + (self.floor - ground) * ((front + 0.35 - v) / 0.35).clamp(0.0, 1.0)
    }

    /// The other way round: `u` and `v` of a place in the world.
    pub fn local(&self, x: f64, z: f64) -> [f64; 2] {
        let (dx, dz) = (x - self.x, z - self.z);
        [dx * self.hz - dz * self.hx, dx * self.hx + dz * self.hz]
    }

    /// Radians from +Z toward +X for something that faces `turn` in the layout.
    pub fn yaw(&self, turn: f64) -> f64 {
        self.hx.atan2(self.hz) + turn
    }

    pub fn seats(&self) -> usize {
        self.nooks.iter().filter(|s| s.use_ == NookUse::Seat).count()
    }

    pub fn is_open(&self, hour: f64) -> bool {
        let h = self.kind.habits();
        (h.opens..h.closes).contains(&hour) || (h.opens..h.closes).contains(&(hour + 24.0))
    }

    /// Metres along its road to its middle.
    pub fn s(&self) -> f64 {
        self.sample as f64 * ROAD_STEP
    }

    /// Whether a piece of road has the way in to its deck beside it, where no parapet may stand.
    pub fn opens_onto(&self, road: usize, sample: usize, side: i32) -> bool {
        self.deck.is_some_and(|d| {
            let u = ((sample as f64 + 0.5) * ROAD_STEP - self.s()) * f64::from(self.side);
            road == self.road && side == -self.side && (u - d.gate).abs() < d.gate_wide / 2.0 + ROAD_STEP / 2.0
        })
    }

    /// How many visitors it can expect, as a share of its seats. It depends on nothing but what it is given, so that a place
    /// nobody has looked at for hours is as busy as it should be.
    pub fn demand(&self, hour: f64, around: Around) -> f64 {
        if !self.is_open(hour) {
            return 0.0;
        }
        let bell = |at: f64, wide: f64| {
            let d = (hour - at + 36.0).rem_euclid(24.0) - 12.0;
            (-(d * d) / (2.0 * wide * wide)).exp()
        };
        let [morning, noon, evening, late] = self.kind.habits().draw;
        let peaks = [morning * bell(8.0, 1.2), noon * bell(13.2, 1.1), evening * bell(17.4, 1.3), late * bell(21.6, 1.8)];
        let hour = 0.12 + 0.88 * peaks.into_iter().fold(0.0, f64::max);
        // People stay under a roof while it rains, and few set out in the first place.
        let weather = (1.0 - 0.45 * around.rain) * (1.0 - 0.35 * around.snow);
        (hour * weather * (0.55 + 0.3 * around.bustle + 0.15 * around.settled)).clamp(0.0, 1.0)
    }

    /// One wall-mounted light per continuous row. Both the bulb and the
    /// light grid use the same point, including the local grade.
    pub fn parking_lamps(walls: &[[f64; 4]]) -> impl Iterator<Item = [f64; 3]> + '_ {
        walls.chunk_by(|a, b| (a[0] + a[3] / 2.0 - b[0] + b[3] / 2.0).abs() < 0.01)
            .map(|row| {
                let [u, y, v, _] = row[row.len() / 2];
                [u, y + 4.1, v + 1.25]
            })
    }

    /// Boxes that stand in for it in physics.
    pub fn solids(&self, name: &str, out: &mut Vec<BoxProp>) {
        let mut add = |u: [f64; 2], up: [f64; 2], v: [f64; 2]| {
            let p = self.world((u[0] + u[1]) / 2.0, (up[0] + up[1]) / 2.0, (v[0] + v[1]) / 2.0);
            let half = Vec3::new((u[1] - u[0]) / 2.0, (up[1] - up[0]) / 2.0, (v[1] - v[0]) / 2.0);
            out.push(BoxProp { id: format!("{name},e{}.{}", self.id, out.len()), surface: Surface::Rock, half, pitch: 0.0, facing: Some(Xz::new(self.hx, self.hz)), position: p });
        };
        let [u, v] = self.house;
        add(u, [-0.5, 3.0], v);
        for &[u, y, v, w] in &self.parking_walls {
            add([u - w / 2., u + w / 2.], [y - 0.18, y + 0.68], [v - 0.21, v + 0.21]);
        }
        for f in &self.furniture {
            let (wide, tall, deep) = match f.what {
                Furniture::Table => (0.55, 0.75, 0.4),
                Furniture::Cot => (0.95, 0.45, 0.5),
                Furniture::Tandoor => (0.55, 0.9, 0.55),
                Furniture::Drum | Furniture::Crates => (0.35, 0.9, 0.35),
                _ => continue,
            };
            // Whatever is turned sideways is as deep as it was wide.
            let (wide, deep) = if f.turn.sin().abs() > 0.7 { (deep, wide) } else { (wide, deep) };
            if f.v > v[1] || f.u < u[0] || f.u > u[1] {
                add([f.u - wide, f.u + wide], [f.up - 0.2, f.up + tall], [f.v - deep, f.v + deep]);
            }
        }
        if let Some(d) = self.deck {
            add(d.u, [d.up - 0.4, d.up], d.v);
            let rail = [d.up, d.up + 1.0];
            add(d.u, rail, [d.v[1] - 0.1, d.v[1]]);
            for u in d.u {
                add([u - 0.05, u + 0.05], rail, d.v);
            }
            let [a, b] = [d.gate - d.gate_wide / 2.0, d.gate + d.gate_wide / 2.0];
            add([d.u[0], a], rail, [d.v[0], d.v[0] + 0.1]);
            add([b, d.u[1]], rail, [d.v[0], d.v[0] + 0.1]);
        }
    }
}

/// What it is like around a place, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    pub bustle: f64,
    pub settled: f64,
    pub rain: f64,
    pub snow: f64,
}

/// The places that have come to life so far: the road, the sample of its lay-by, what it is, its name and its board.
const PLACES: [(&str, usize, EstablishmentKind, &str, usize); 4] = [
    ("naggar", 70, EstablishmentKind::Riverside, "Beas Cafe", 23),
    ("naggar", 237, EstablishmentKind::ChaiStall, "Negi Tea Stall", 24),
    ("trunk", 14374, EstablishmentKind::Restaurant, "Himalayan Highway Restaurant", 25),
    ("naggar", 1372, EstablishmentKind::Dhaba, "Pahari Dhaba", 21),
];

/// Every place of a land. The land of the original has none.
pub fn establishments_of(land: &Land) -> &[Establishment] {
    land.establishments.get_or_init(|| if land.organic { PLACES.iter().filter_map(|p| settle(land, *p)).collect() } else { Vec::new() })
}

/// The place that has taken over a site, if one has.
pub fn establishment_at<'a>(land: &'a Land, site: &Site) -> Option<&'a Establishment> {
    establishments_of(land).iter().find(|e| site.road == Some(e.road) && site.sample == e.sample)
}

fn settle(land: &Land, (road, sample, kind, name, board): (&str, usize, EstablishmentKind, &'static str, usize)) -> Option<Establishment> {
    let l = land.data.roads.iter().position(|r| r.id == road)?;
    let site = sites_of(land).all.iter().find(|s| s.road == Some(l) && s.sample == sample)?;
    let r = &land.roads[l];
    let aside = f64::from(site.side) * ((site.x - r.x[sample]) * f64::from(r.hz[sample]) - (site.z - r.z[sample]) * f64::from(r.hx[sample]));
    let e = Establishment {
        id: (l as u32) << 20 | sample as u32,
        kind,
        name,
        board,
        x: site.x,
        y: site.y,
        z: site.z,
        hx: site.hx,
        hz: site.hz,
        road: l,
        sample,
        side: site.side,
        aside,
        paved: f64::from(r.paved[sample]),
        seed: site.seed,
        grade: (r.y[sample + 5] - r.y[sample - 5]) / (10.0 * ROAD_STEP) * f64::from(site.side),
        floor: 0.0,
        house: [[0.0; 2]; 2],
        porch: 0.0,
        aisle: 0.0,
        deck: None,
        spaces: vec![],
        parking_walls: vec![],
        nooks: vec![],
        furniture: vec![],
        lamps: vec![],
        chimney: [0.0; 3],
        kettle: [0.0; 3],
    };
    let mut plan = Plan { e, table: 0 };
    match kind {
        EstablishmentKind::ChaiStall => plan.chai_stall(),
        EstablishmentKind::Dhaba => plan.dhaba(),
        EstablishmentKind::Restaurant => plan.restaurant(),
        EstablishmentKind::Riverside => plan.riverside(),
    }
    let mut e = plan.e;
    for bay in &e.spaces {
        if let crate::ParkingLayout::Row { pitch, centre, .. } = bay.layout {
            let u = (bay.s - e.s()) * f64::from(e.side);
            let v = e.aside - e.paved - centre - 3.15;
            let p = e.world(u, 0., v);
            e.parking_walls.push([u, land.height_at(p.x, p.z, &[]) - e.y, v, pitch]);
        }
    }
    e.floor = e.grade.abs() * e.house[0][1] + 0.08;
    // The layouts are flat, and the ground is not.
    let lift: Vec<f64> = e.furniture.iter().map(|f| e.stand(f.u, f.v)).collect();
    e.furniture.iter_mut().zip(lift).for_each(|(f, up)| f.up += up);
    let lift: Vec<f64> = e.nooks.iter().map(|s| e.stand(s.u, s.v)).collect();
    e.nooks.iter_mut().zip(lift).for_each(|(s, up)| s.up = up);
    for l in &mut e.lamps {
        l[1] += if l[2] > e.aside { 0.0 } else { e.floor };
    }
    e.lamps.extend(Establishment::parking_lamps(&e.parking_walls));
    e.chimney[1] += e.floor;
    e.kettle[1] += e.floor;
    Some(e)
}

const HALF: f64 = std::f64::consts::PI;
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;
/// Heights of what people sit on.
const CHAIR: f64 = 0.43;
const BENCH: f64 = 0.44;
const COT: f64 = 0.42;

/// A layout on its way.
struct Plan {
    e: Establishment,
    table: u8,
}

impl Plan {
    fn luck(&self, n: usize) -> f64 {
        crate::noise::hash2(self.e.seed, n as i32, 1201)
    }

    fn put(&mut self, what: Furniture, u: f64, v: f64, up: f64, turn: f64) {
        let luck = self.luck(self.e.furniture.len());
        self.e.furniture.push(Furnishing { what, u, v, up, turn, luck });
    }

    fn spot(&mut self, use_: NookUse, [u, v]: [f64; 2], turn: f64, seat: f64, covered: bool, from: [f64; 2]) {
        self.e.nooks.push(Nook { use_, u, v, up: 0.0, turn, seat, table: self.table, covered, from });
    }

    /// A table with a seat on each of the sides asked for: `-u`, `+u`, `-v`, `+v`.
    fn table(&mut self, [u, v]: [f64; 2], sides: [bool; 4], bench: bool, covered: bool) {
        self.table += 1;
        self.put(Furniture::Table, u, v, 0.0, 0.0);
        let aisle = match self.e.deck {
            Some(d) if v > d.v[0] => d.aisle,
            _ => self.e.aisle,
        };
        // Whoever sits at the far side comes round the corner of the table.
        let near = (aisle - v).signum();
        for (n, _) in sides.into_iter().enumerate().filter(|s| s.1) {
            let (du, dv, turn) = [(-0.92, 0.0, QUARTER), (0.92, 0.0, -QUARTER), (0.0, -0.78, 0.0), (0.0, 0.78, HALF)][n];
            // Nobody puts a chair down exactly square.
            let k = self.e.nooks.len();
            let (skew, slip) = ((self.luck(200 + k) - 0.5) * 0.35, (self.luck(300 + k) - 0.5) * 0.12);
            let (what, seat, skew) = if bench { (Furniture::Bench, BENCH, 0.0) } else { (Furniture::Chair, CHAIR, skew) };
            let at = [u + du + if n > 1 { slip } else { 0.0 }, v + dv + if n < 2 { slip } else { 0.0 }];
            if !bench || n > 1 {
                self.put(what, at[0], at[1], 0.0, turn + skew);
            }
            let around = if n < 2 { at[0] + du.signum() * 0.1 } else { u + 1.25 * if n == 2 && k % 2 == 0 { -1.0 } else { 1.0 } };
            let from = if n == 3 && near > 0.0 || n == 2 && near < 0.0 { [at[0], at[1] + near * 0.5] } else { [around, if n < 2 { at[1] + near * 0.7 } else { at[1] }] };
            self.spot(NookUse::Seat, at, turn + skew, seat, covered, from);
        }
    }

    /// A long bench whose sitters look along `turn`.
    fn bench(&mut self, [u, v]: [f64; 2], turn: f64, seats: &[f64], covered: bool) {
        self.table += 1;
        self.put(Furniture::Bench, u, v, 0.0, turn);
        for &along in seats {
            let (sn, cs) = turn.sin_cos();
            let at = [u + cs * along, v - sn * along];
            self.spot(NookUse::Seat, at, turn, BENCH, covered, [at[0] + sn * 0.7, at[1] + cs * 0.7]);
        }
    }

    /// A rope cot along `u`, for one or two who have driven far.
    fn cot(&mut self, [u, v]: [f64; 2], covered: bool) {
        self.table += 1;
        self.put(Furniture::Cot, u, v, 0.0, 0.0);
        for along in [-0.5, 0.45] {
            self.spot(NookUse::Seat, [u + along, v + 0.16], 0.0, COT, covered, [u + along, v + 0.95]);
        }
    }

    /// Room for vehicles at these places along `u`.
    fn park(&mut self, places: &[(f64, f64)]) {
        for &(u, long) in places {
            self.e.spaces.push(ParkingSpace::parallel(self.e.s() + u * f64::from(self.e.side), 0.42, long));
        }
    }

    // Two forecourts either side of the dining area. A long vehicle can
    // pull up parallel in front without crossing either reversing area.
    fn forecourt(&mut self, inner: f64, count: usize, pitch: f64, long: f64) {
        let e = &mut self.e;
        let outer = inner + (count - 1) as f64 * pitch;
        for (group, start) in [(0, -outer), (1, inner)] {
            let s = e.s() + start * f64::from(e.side);
            e.spaces.extend(ParkingSpace::row(s, e.side, group, count, pitch, 10.1));
        }
        e.spaces.push(ParkingSpace::parallel(e.s(), 1.12, long));
    }

    /// A shack of planks and tin on the outside of a bend, with the valley across the road.
    fn chai_stall(&mut self) {
        self.e.house = [[-1.7, 1.7], [-3.1, -0.9]];
        self.e.porch = 1.5;
        self.e.aisle = 1.05;
        self.park(&[(16.0, 7.5), (-15.0, 5.5)]);
        self.spot(NookUse::Cook, [-0.35, -1.72], 0.0, 0.0, true, [-0.35, -1.72]);
        self.spot(NookUse::Serve, [1.0, 0.0], HALF, 0.0, true, [1.0, 0.6]);
        self.spot(NookUse::Stand, [-1.05, 0.05], HALF - 0.5, 0.0, true, [-1.05, 0.7]);
        self.put(Furniture::Stove, -0.45, -1.18, 0.86, 0.0);
        self.bench([-3.3, -1.1], 0.0, &[-0.55, 0.15, 0.62], false);
        self.bench([2.95, -0.95], 0.0, &[-0.5, 0.4], false);
        self.table([5.4, -1.1], [true, true, true, false], false, false);
        for (n, (u, v)) in [(-6.6, 0.4), (-7.5, 0.55), (8.3, 0.4)].into_iter().enumerate() {
            self.table = 40 + n as u8;
            self.spot(NookUse::Look, [u, v], 0.15 - 0.2 * n as f64, 0.0, false, [u, v + 0.4]);
        }
        self.put(Furniture::Crates, 2.05, -2.3, 0.0, 0.2);
        self.put(Furniture::Drum, -2.1, -2.5, 0.0, 0.0);
        self.put(Furniture::Gas, -1.95, -1.55, 0.0, 0.0);
        self.put(Furniture::Pots, 0.75, -1.15, 0.86, 0.0);
        self.put(Furniture::Bin, 4.05, -2.6, 0.0, 0.0);
        self.e.lamps = vec![[-0.2, 2.15, -0.7]];
        self.e.chimney = [-1.0, 2.75, -2.2];
        self.e.kettle = [-0.62, 1.22, -1.16];
    }

    fn dhaba(&mut self) {
        self.e.house = [[-5.2, 5.2], [-5.5, -0.5]];
        self.e.porch = 3.1;
        self.e.aisle = 4.0;
        self.forecourt(21.0, 3, 3.65, 9.5);
        self.spot(NookUse::Cook, [3.5, -1.55], 0.0, 0.0, true, [3.5, -1.55]);
        self.spot(NookUse::Cook, [2.2, -1.6], 0.25, 0.0, true, [2.2, -1.6]);
        self.spot(NookUse::Serve, [2.6, 0.45], HALF, 0.0, true, [2.6, 1.4]);
        self.spot(NookUse::Serve, [1.35, 0.5], 0.3, 0.0, true, [1.35, 1.4]);
        self.put(Furniture::Stove, 2.35, -0.95, 0.86, 0.0);
        self.put(Furniture::Tandoor, 3.75, -0.95, 0.0, 0.0);
        self.table([-3.7, 1.0], [true, true, true, true], false, true);
        self.table([-0.9, 1.05], [true, true, true, false], false, true);
        self.table([-3.4, -2.9], [true, true, false, true], false, true);
        self.table([-8.3, 0.3], [false, false, true, true], true, false);
        self.table([-11.6, 0.5], [true, true, true, false], false, false);
        self.cot([8.3, -0.6], false);
        self.cot([11.4, -1.2], false);
        for (n, (u, v)) in [(-15.2, 2.9), (-16.1, 2.7), (15.0, 2.9)].into_iter().enumerate() {
            self.table = 40 + n as u8;
            self.spot(NookUse::Look, [u, v], 0.2 - 0.25 * n as f64, 0.0, false, [u, v + 0.5]);
        }
        self.put(Furniture::Basin, 5.75, -0.9, 0.0, QUARTER);
        self.put(Furniture::Drum, 5.8, -2.2, 0.0, 0.0);
        self.put(Furniture::Drum, 5.85, -2.95, 0.0, 0.0);
        self.put(Furniture::Gas, 5.6, -3.7, 0.0, 0.0);
        self.put(Furniture::Gas, 5.95, -3.95, 0.0, 0.0);
        self.put(Furniture::Crates, -5.75, -1.3, 0.0, QUARTER);
        self.put(Furniture::Crates, -5.7, -2.2, 0.0, QUARTER);
        self.put(Furniture::Cooler, 0.55, -0.1, 0.0, 0.0);
        self.put(Furniture::Pots, 2.9, -0.85, 0.86, 0.0);
        self.put(Furniture::Bin, -6.3, 1.9, 0.0, 0.0);
        self.e.lamps = vec![[2.9, 2.35, -1.2], [-3.4, 2.3, 0.8], [-3.4, 2.4, -2.9], [0.2, 2.3, 1.0]];
        self.e.chimney = [4.3, 3.7, -3.6];
        self.e.kettle = [2.18, 1.22, -0.93];
    }

    fn restaurant(&mut self) {
        self.e.house = [[-8.6, 8.6], [-5.6, -0.5]];
        self.e.porch = 2.2;
        self.e.aisle = 4.9;
        self.forecourt(23.2, 5, 3.2, 11.5);
        self.spot(NookUse::Cook, [6.4, -1.55], 0.0, 0.0, true, [6.4, -1.55]);
        self.spot(NookUse::Cook, [4.7, -1.6], 0.2, 0.0, true, [4.7, -1.6]);
        self.spot(NookUse::Serve, [5.6, 0.5], HALF, 0.0, true, [5.6, 1.5]);
        self.spot(NookUse::Serve, [3.5, 0.6], 0.2, 0.0, true, [3.5, 1.5]);
        self.spot(NookUse::Serve, [-7.6, 0.4], 0.4, 0.0, true, [-7.6, 1.5]);
        self.put(Furniture::Stove, 4.9, -0.95, 0.86, 0.0);
        self.put(Furniture::Tandoor, 6.7, -0.95, 0.0, 0.0);
        for (n, u) in [-6.4, -3.3, -0.2].into_iter().enumerate() {
            self.table([u, -2.9], [true, true, n != 1, n != 2], false, true);
        }
        for (n, u) in [-5.6, -2.0, 1.4].into_iter().enumerate() {
            self.table([u, 1.0], [true, true, n == 1, n != 1], false, true);
        }
        for (n, u) in [-11.8, -15.2, 11.6].into_iter().enumerate() {
            self.table([u, 1.0], [true, true, n != 1, false], false, false);
            self.put(Furniture::Umbrella, u, 1.0, 0.0, 0.0);
        }
        self.cot([15.4, -1.0], false);
        self.cot([18.4, -1.3], false);
        for (n, (u, v)) in [(-19.0, 3.4), (-19.9, 3.1), (21.5, 3.2)].into_iter().enumerate() {
            self.table = 40 + n as u8;
            self.spot(NookUse::Look, [u, v], 0.2 - 0.25 * n as f64, 0.0, false, [u, v + 0.5]);
        }
        self.put(Furniture::Cooler, 2.7, -0.1, 0.0, 0.0);
        self.put(Furniture::Pots, 5.7, -0.85, 0.86, 0.0);
        self.put(Furniture::Basin, 9.15, -0.9, 0.0, QUARTER);
        self.put(Furniture::Drum, 9.2, -2.4, 0.0, 0.0);
        self.put(Furniture::Gas, 9.0, -3.4, 0.0, 0.0);
        self.put(Furniture::Gas, 9.35, -3.7, 0.0, 0.0);
        self.put(Furniture::Gas, 9.0, -4.0, 0.0, 0.0);
        self.put(Furniture::Crates, -9.15, -1.6, 0.0, QUARTER);
        self.put(Furniture::Crates, -9.2, -2.5, 0.0, QUARTER);
        self.put(Furniture::Bin, -9.4, 1.8, 0.0, 0.0);
        self.e.lamps = vec![[5.6, 2.45, -1.3], [-6.4, 2.45, -2.8], [-1.6, 2.45, -2.8], [-3.8, 2.4, 1.0], [2.2, 2.4, 1.0]];
        self.e.chimney = [7.4, 4.3, -3.9];
        self.e.kettle = [4.73, 1.22, -0.93];
    }

    fn riverside(&mut self) {
        self.e.house = [[-3.6, 3.6], [-3.2, -0.4]];
        self.e.porch = 1.5;
        self.e.aisle = 1.9;
        self.park(&[(19.0, 5.5), (-1.0, 5.5), (-18.0, 5.5)]);
        // The far side of the road, and a little more to be clear of its edge.
        let edge = self.e.aside + self.e.paved + 1.6;
        let deck = Deck { u: [-7.5, 7.5], v: [edge, edge + 6.2], up: 0.12, gate: 4.2, gate_wide: 2.4, aisle: edge + 1.0 };
        self.e.deck = Some(deck);
        self.spot(NookUse::Cook, [1.8, -1.5], 0.0, 0.0, true, [1.8, -1.5]);
        self.spot(NookUse::Cook, [0.5, -1.55], 0.2, 0.0, true, [0.5, -1.55]);
        self.spot(NookUse::Serve, [1.6, 0.4], HALF, 0.0, true, [1.6, 1.1]);
        self.spot(NookUse::Serve, [6.0, edge + 0.6], 0.0, 0.0, false, [6.0, edge + 1.0]);
        self.put(Furniture::Stove, 1.7, -0.9, 0.86, 0.0);
        self.table([-2.2, 0.45], [true, true, false, false], false, true);
        for (n, u) in [-5.4, -1.9, 1.6, 5.2].into_iter().enumerate() {
            self.table([u, deck.v[1] - 1.75], [true, true, true, n % 2 == 1], false, n < 2);
        }
        for (n, u) in [-3.65, 3.4].into_iter().enumerate() {
            self.table = 40 + n as u8;
            self.spot(NookUse::Look, [u, deck.v[1] - 0.45], 0.0, 0.0, false, [u, deck.v[1] - 1.0]);
        }
        self.table = 42;
        self.spot(NookUse::Look, [-6.7, edge + 0.9], -0.5, 0.0, false, [-6.4, edge + 1.0]);
        self.put(Furniture::Cooler, 2.95, -0.05, 0.0, 0.0);
        self.put(Furniture::Pots, 0.65, -0.85, 0.86, 0.0);
        self.put(Furniture::Drum, 4.1, -1.2, 0.0, 0.0);
        self.put(Furniture::Gas, 4.0, -2.0, 0.0, 0.0);
        self.put(Furniture::Crates, -4.15, -1.2, 0.0, QUARTER);
        self.put(Furniture::Bin, -4.6, 0.3, 0.0, 0.0);
        self.e.lamps = vec![[1.4, 2.35, -1.1], [-2.2, 2.3, 0.4], [-3.6, 2.5, deck.v[1] - 1.9], [3.4, 2.5, deck.v[1] - 1.9]];
        self.e.chimney = [2.7, 3.4, -2.4];
        self.e.kettle = [1.53, 1.22, -0.88];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::himachal::climate::REAL_HEIGHT;

    fn land() -> Land {
        Land::load(include_bytes!("../../../../assets/himachal.world")).expect("the map").enliven()
    }

    #[test]
    fn places_keep_their_identity_and_the_original_has_none() {
        let plain = Land::load(include_bytes!("../../../../assets/himachal.world")).expect("the map");
        assert!(establishments_of(&plain).is_empty());
        let (a, b) = (land(), land());
        let (a, b) = (establishments_of(&a), establishments_of(&b));
        assert_eq!(a.len(), PLACES.len());
        assert_eq!(a, b);
        for (n, e) in a.iter().enumerate() {
            assert!(a[..n].iter().all(|o| o.id != e.id));
            assert!(e.seats() >= 6 && !e.spaces.is_empty() && !e.kind.habits().services.is_empty());
        }
    }

    #[test]
    fn everything_stands_on_level_ground_and_clear_of_the_road() {
        let land = land();
        for e in establishments_of(&land) {
            let r = &land.roads[e.road];
            let on_deck = |v: f64| e.deck.is_some_and(|d| v >= d.v[0]);
            let far = |v: f64| e.aside - v;
            for (u, v) in e.furniture.iter().map(|f| (f.u, f.v)).chain(e.nooks.iter().map(|s| (s.u, s.v))) {
                assert!(far(v).abs() > e.paved + 0.5, "{}: something stands on the road at {u} {v}", e.name);
                if on_deck(v) {
                    continue;
                }
                let p = e.world(u, 0.0, v);
                let up = land.height_at(p.x, p.z, &[]) - e.y;
                assert!((up - e.grade * u).abs() < 0.35, "{}: the ground at {u} {v} is {up:.2} m up", e.name);
            }
            for s in &e.spaces {
                let i = (s.s / ROAD_STEP) as usize;
                let deep = f64::from(r.level[i]) + f64::from(r.lay[i]) * f64::from(e.side);
                let (depth, width) = match s.layout {
                    crate::ParkingLayout::Parallel => (2.6, s.long),
                    crate::ParkingLayout::Row { pitch, .. } => (s.long, pitch),
                };
                assert!(e.paved + s.gap + depth < deep, "{}: a vehicle hangs over the edge of the lay-by", e.name);
                // Nobody walks or sits where they park.
                let v = [far(e.paved + s.gap + depth), far(e.paved + s.gap)];
                let u = (s.s - e.s()) * f64::from(e.side);
                let clash = e.furniture.iter().any(|f| f.v + 0.4 > v[0] && f.v < v[1] && (f.u - u).abs() < width / 2.0);
                assert!(!clash, "{}: a table stands in a parking space", e.name);
            }
            if let Some(d) = e.deck {
                let p = e.world(0.0, 0.0, d.v[1]);
                assert!(land.height_at(p.x, p.z, &[]) < e.y - 1.0, "the deck should stand above a drop");
            }
            assert!(e.y * REAL_HEIGHT > 900.0);
        }
    }

    #[test]
    fn each_space_can_be_reached_past_the_one_before_it() {
        let land = land();
        for e in establishments_of(&land) {
            for (n, a) in e.spaces.iter().enumerate() {
                for b in &e.spaces[n + 1..] {
                    if let (crate::ParkingLayout::Row { pitch, .. }, crate::ParkingLayout::Row { .. }) = (a.layout, b.layout) {
                        assert!((a.s - b.s).abs() >= pitch - 1e-6);
                        continue;
                    }
                    let free = (a.s - b.s).abs() - (a.long + b.long) / 2.0;
                    assert!(free > 7.5, "{}: {free:.1} m between two vehicles", e.name);
                }
            }
        }
    }

    #[test]
    fn hours_and_weather_change_how_busy_it_is() {
        let land = land();
        let fine = Around { bustle: 0.8, settled: 0.2, rain: 0.0, snow: 0.0 };
        for e in establishments_of(&land) {
            let at = |hour: f64| e.demand(hour, fine);
            assert_eq!(e.demand(3.5, fine), 0.0, "{} is open at half past three", e.name);
            assert!(at(13.2) > at(10.6) && at(17.4) > at(15.4) || e.kind == EstablishmentKind::ChaiStall);
            assert!(e.demand(13.0, Around { rain: 1.0, ..fine }) < at(13.0) * 0.7);
        }
        let [stall, hall] = [EstablishmentKind::ChaiStall, EstablishmentKind::Restaurant].map(|k| establishments_of(&land).iter().find(|e| e.kind == k).expect("one of each"));
        assert!(stall.demand(8.0, fine) > stall.demand(13.2, fine), "a stall lives on the morning");
        assert!(!stall.is_open(23.0) && hall.is_open(23.0) && hall.is_open(1.0), "drivers eat late");
    }
}
