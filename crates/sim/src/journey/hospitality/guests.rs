//! Somebody at a place beside the road, and the few things that everybody there knows how to do. A visit, a round with the
//! tea and a morning at the stove are all lists of these [`Step`]s, so that new behaviour is a new list and not new code.
use super::{Stir, Stirs};
use crate::math::clamp;
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};
use world::{hash2, Establishment, Land, NookUse, RoadNet, Vec3};

/// What somebody does, as far as others can see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Activity {
    WalkTo,
    #[default]
    Stand,
    Eat,
    Drink,
    Talk,
    Work,
    /// Puts something down in front of somebody.
    Serve,
    LookAround,
    Wait,
    /// Half in and half out of a vehicle.
    Ride,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Role {
    Cook,
    Waiter,
    Driver,
    Tourist,
    #[default]
    Local,
    Child,
}

impl Role {
    pub fn is_staff(self) -> bool {
        matches!(self, Self::Cook | Self::Waiter)
    }
}

/// What the right hand holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Held {
    Glass,
    Plate,
    Kettle,
    Ladle,
    Phone,
}

/// One thing after another. Places are in the layout of the establishment, `u` and `v`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    WalkTo([f64; 2]),
    /// Waits at the kerb until nobody comes, and then goes over.
    Cross([f64; 2]),
    /// Turns on the spot, to an angle of the layout.
    Face(f64),
    /// Sits down at a nook, from beside it.
    Sit(usize),
    Rise,
    Do(Activity, f64),
    /// Eats, drinks, talks and looks about until the party leaves.
    Linger,
    /// Out of sight inside a vehicle.
    Inside(f64),
    /// Out of a vehicle to a place beside it, or into it from there.
    Alight([f64; 2]),
    Board([f64; 2]),
    Take(Option<Held>),
    /// Brings a party what it asked for.
    Hand(usize),
    /// Walks on until nobody sees them go.
    Leave,
}

/// Seconds that it takes to sit down or get up, and to get out of a vehicle.
const SITS: f64 = 1.15;
const ALIGHTS: f64 = 1.5;
/// Height of a seat in a vehicle.
const CAR_SEAT: f64 = 0.55;

/// One person. What the picture needs is public.
#[derive(Clone, Debug, Default)]
pub struct Somebody {
    /// Whether they can be seen. Those inside a vehicle cannot.
    pub here: bool,
    pub role: Role,
    pub woman: bool,
    pub size: f64,
    pub luck: f64,
    /// Where they stand in the world, now and in the tick before.
    pub at: Vec3,
    pub was: Vec3,
    pub yaw: f64,
    pub pace: f64,
    /// From 0 on their feet to 1 on a seat, and how high that is.
    pub seated: f64,
    pub seat: f64,
    pub table: bool,
    pub doing: Activity,
    pub holds: Option<Held>,
    /// Where they look, in radians to the left.
    pub gaze: f64,
    pub jumps: u32,
    /// The nook that is theirs, by its number.
    pub nook: Option<usize>,

    pub(super) used: bool,
    pub(super) place: usize,
    pub(super) party: Option<usize>,
    pub(super) plan: VecDeque<Step>,
    pub(super) spot: [f64; 2],
    turn: f64,
    /// Where they were when they began to get out or in.
    held_at: [f64; 2],
    clock: f64,
    /// Seconds until they think of something else to do.
    mood: f64,
    pub(super) bites: i32,
    pub(super) sips: i32,
    /// How many of their steps have begun, for chance.
    n: i32,
}

/// What somebody has to know of the world to take a step.
pub(super) struct Scene<'a> {
    pub e: &'a Establishment,
    pub land: &'a Land,
    pub dt: f64,
    /// Whether the road can be crossed at a place of the layout, within some seconds.
    pub clear: &'a dyn Fn(f64, f64) -> bool,
    /// Whether nobody would see them vanish.
    pub unseen: &'a dyn Fn(Vec3) -> bool,
    /// Trucks of players: place in the layout and how far to keep from them.
    pub trucks: &'a [[f64; 2]],
    /// Whether their party is about to go.
    pub leaving: bool,
    /// Where whoever speaks in their party is.
    pub speaker: Option<[f64; 2]>,
    pub company: bool,
}

/// What came of a step, for whoever keeps the books.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum News {
    Boarded,
    Served(usize),
    Gone,
}

pub(super) fn ground(e: &Establishment, land: &Land, [u, v]: [f64; 2]) -> Vec3 {
    let flat = e.world(u, 0.0, v);
    // Far along, people follow the road, which bends away from the layout.
    let along = clamp((u.abs() - 36.0) / 10.0, 0.0, 1.0);
    if along == 0.0 {
        let y = if u.abs() < 14.0 { e.y + e.stand(u, v) } else { land.height_at(flat.x, flat.z, &[]) };
        return Vec3::new(flat.x, y, flat.z);
    }
    let side = f64::from(e.side);
    let on = RoadNet::new(land).spot(e.road, e.s() + side * u, side * (e.aside - v));
    let (x, z) = (flat.x + (on.x - flat.x) * along, flat.z + (on.z - flat.z) * along);
    Vec3::new(x, land.height_at(x, z, &[]), z)
}

fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Somebody {
    pub(super) fn dice(&mut self) -> f64 {
        self.n += 1;
        hash2((self.luck * 1e6) as i32, self.n, 977)
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.dice()
    }

    /// Becomes somebody else, at a place.
    pub(super) fn begin(&mut self, role: Role, woman: bool, luck: f64, spot: [f64; 2], turn: f64) {
        let mut plan = std::mem::take(&mut self.plan);
        plan.clear();
        let size = if role == Role::Child { 0.62 + 0.16 * luck } else if woman { 0.92 + 0.06 * luck } else { 0.98 + 0.07 * luck };
        *self = Self { here: true, role, woman, size, luck, jumps: self.jumps + 1, used: true, plan, spot, turn, ..Self::default() };
    }

    pub(super) fn end(&mut self) {
        (self.here, self.used, self.party, self.nook) = (false, false, None, None);
        self.plan.clear();
        self.jumps += 1;
    }

    /// Puts them on their seat at once.
    pub(super) fn settle(&mut self, e: &Establishment, land: &Land, nook: usize) {
        let k = &e.nooks[nook];
        (self.spot, self.turn, self.nook) = ([k.u, k.v], k.turn, Some(nook));
        (self.seated, self.seat, self.table) = (f64::from(k.seat > 0.0), k.seat, has_table(e, nook));
        self.at = ground(e, land, self.spot);
        self.at.y = e.y + k.up;
        (self.was, self.yaw) = (self.at, e.yaw(k.turn));
    }

    /// Beside their seat, on the side that they come from.
    fn beside(e: &Establishment, nook: usize) -> [f64; 2] {
        let k = &e.nooks[nook];
        let (sn, cs) = k.turn.sin_cos();
        // To the left or right of whoever sits there.
        let left = if (k.from[0] - k.u) * cs - (k.from[1] - k.v) * sn >= 0.0 { 1.0 } else { -1.0 };
        let far = if has_table(e, nook) { 0.5 } else { 0.0 };
        [k.u + cs * left * far + sn * 0.3 * f64::from(far == 0.0), k.v - sn * left * far + cs * 0.3 * f64::from(far == 0.0)]
    }

    /// One moment. Tells what came of it.
    pub(super) fn live(&mut self, s: &Scene, stirs: &mut Stirs) -> Option<News> {
        self.was = self.at;
        let dt = s.dt;
        let mut news = None;
        let mut look = 0.0;
        match self.plan.front().copied() {
            None => self.slow(dt),
            Some(step) => {
                let first = self.clock == 0.0;
                self.clock += dt;
                let done = match step {
                    Step::WalkTo(to) => self.walk(s, to, 1.0),
                    Step::Cross(to) => {
                        let far = (to[1] - self.spot[1]).abs();
                        // Once on the road they do not stop.
                        if self.doing != Activity::WalkTo && !(s.clear)(self.spot[0], far / 1.35 + 1.4) {
                            self.slow(dt);
                            self.face((to[0] - self.spot[0]).atan2(to[1] - self.spot[1]), dt);
                            self.doing = Activity::Wait;
                            look = 0.9 * (self.clock * 0.9).sin();
                            false
                        } else {
                            self.walk(s, to, 1.22)
                        }
                    }
                    Step::Face(turn) => {
                        self.slow(dt);
                        self.doing = Activity::Stand;
                        self.face(turn, dt)
                    }
                    Step::Sit(nook) => {
                        let k = s.e.nooks[nook];
                        let from = Self::beside(s.e, nook);
                        self.slow(dt);
                        (self.seat, self.table) = (k.seat, has_table(s.e, nook));
                        if self.seated == 0.0 && !self.face(k.turn, dt) {
                            self.doing = Activity::Stand;
                            false
                        } else {
                            if self.seated == 0.0 {
                                stirs.add(Stir::Chair, self.at, 0.4 + 0.4 * self.luck);
                            }
                            self.doing = Activity::Wait;
                            self.seated = (self.seated + dt / SITS).min(1.0);
                            self.slide(from, [k.u, k.v]);
                            self.seated == 1.0
                        }
                    }
                    Step::Rise => {
                        if first && self.seated > 0.0 {
                            stirs.add(Stir::Chair, self.at, 0.5 + 0.4 * self.luck);
                        }
                        self.holds = None;
                        self.doing = Activity::Stand;
                        if let Some(nook) = self.nook {
                            self.seated = (self.seated - dt / SITS).max(0.0);
                            let k = s.e.nooks[nook];
                            if k.seat > 0.0 {
                                self.slide(Self::beside(s.e, nook), [k.u, k.v]);
                            }
                        }
                        if self.seated == 0.0 { self.nook = None }
                        self.seated == 0.0
                    }
                    Step::Do(what, seconds) => {
                        self.slow(dt);
                        self.doing = what;
                        self.clock >= seconds
                    }
                    Step::Linger => {
                        self.slow(dt);
                        look = self.linger(s, stirs);
                        s.leaving
                    }
                    Step::Inside(seconds) => {
                        self.here = false;
                        self.at = ground(s.e, s.land, self.spot);
                        self.was = self.at;
                        self.clock >= seconds
                    }
                    Step::Alight(to) | Step::Board(to) => {
                        let out = matches!(step, Step::Alight(_));
                        if first {
                            stirs.add(Stir::Door, self.at, 0.6 + 0.4 * self.luck);
                            self.here = true;
                            self.seat = CAR_SEAT;
                            self.table = false;
                        }
                        let t = (self.clock / ALIGHTS).min(1.0);
                        self.doing = Activity::Ride;
                        self.pace = 0.0;
                        let e = t * t * (3.0 - 2.0 * t);
                        let begun = if first { self.spot } else { self.held_at };
                        self.held_at = begun;
                        self.spot = [begun[0] + (to[0] - begun[0]) * e, begun[1] + (to[1] - begun[1]) * e];
                        self.seated = if out { 1.0 - e } else { e };
                        // Whoever gets in turns round first, and looks ahead once inside.
                        self.face(if out { (to[0] - begun[0]).atan2(to[1] - begun[1]) } else { PI / 2.0 }, dt);
                        if t == 1.0 {
                            stirs.add(Stir::Door, self.at, 0.8);
                            if !out {
                                self.here = false;
                                news = Some(News::Boarded);
                            }
                            self.seated = 0.0;
                        }
                        t == 1.0
                    }
                    Step::Take(what) => {
                        self.holds = what;
                        true
                    }
                    Step::Hand(party) => {
                        self.slow(dt);
                        self.doing = Activity::Serve;
                        let done = self.clock > 1.7;
                        if done {
                            stirs.add(Stir::Crockery, self.at, 0.7);
                            news = Some(News::Served(party));
                            self.holds = None;
                        }
                        done
                    }
                    Step::Leave => {
                        let far = if self.spot[0] >= 0.0 { 1.0 } else { -1.0 };
                        let kerb = s.e.aside - s.e.paved - 0.75;
                        self.walk(s, [self.spot[0] + 5.0 * far, kerb], 1.0);
                        let gone = self.spot[0].abs() > 45.0 && (s.unseen)(self.at) || self.spot[0].abs() > 260.0;
                        if gone { news = Some(News::Gone) }
                        gone
                    }
                };
                if done {
                    self.plan.pop_front();
                    self.clock = 0.0;
                }
            }
        }
        self.shy(s);
        self.gaze += (look - self.gaze) * (1.0 - (-4.0 * dt).exp());
        let floor = ground(s.e, s.land, self.spot);
        self.at = floor;
        if self.pace > 0.25 {
            let (dx, dz) = (self.at.x - self.was.x, self.at.z - self.was.z);
            if dx.hypot(dz) > 1e-4 {
                self.yaw += wrap(dx.atan2(dz) - self.yaw) * (1.0 - (-9.0 * dt).exp());
            }
        } else {
            self.yaw = s.e.yaw(self.turn);
        }
        news
    }

    /// Between the place beside the seat and the seat.
    fn slide(&mut self, from: [f64; 2], to: [f64; 2]) {
        let t = self.seated * self.seated * (3.0 - 2.0 * self.seated);
        self.spot = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
    }

    fn slow(&mut self, dt: f64) {
        self.pace = (self.pace - 3.0 * dt).max(0.0);
    }

    fn face(&mut self, turn: f64, dt: f64) -> bool {
        let off = wrap(turn - self.turn);
        self.turn += clamp(off, -3.4 * dt, 3.4 * dt);
        off.abs() < 0.08
    }

    fn walk(&mut self, s: &Scene, to: [f64; 2], hurry: f64) -> bool {
        let (du, dv) = (to[0] - self.spot[0], to[1] - self.spot[1]);
        let far = du.hypot(dv);
        self.doing = Activity::WalkTo;
        self.seated = 0.0;
        let on = matches!(self.plan.get(1), Some(Step::WalkTo(_) | Step::Cross(_) | Step::Leave));
        if far < if on { 0.3 } else { 0.06 } {
            return true;
        }
        let way = du.atan2(dv);
        self.face(way, s.dt * 1.6);
        // Slower while they turn, and before they stop.
        let off = wrap(way - self.turn).abs();
        let own = (1.02 + 0.32 * self.luck) * hurry * if self.role == Role::Waiter { 1.12 } else { 1.0 };
        let wanted = own * (1.0 - 0.75 * (off / 1.6).min(1.0)) * if on { 1.0 } else { (far / 0.6).clamp(0.25, 1.0) };
        self.pace += clamp(wanted - self.pace, -3.0 * s.dt, 2.0 * s.dt);
        let step = (self.pace * s.dt).min(far);
        self.spot = [self.spot[0] + du / far * step, self.spot[1] + dv / far * step];
        false
    }

    /// Steps out of the way of a truck.
    fn shy(&mut self, s: &Scene) {
        if self.seated > 0.0 || !self.here || self.doing == Activity::Ride {
            return;
        }
        for t in s.trucks {
            let (du, dv) = (self.spot[0] - t[0], self.spot[1] - t[1]);
            let far = du.hypot(dv).max(0.05);
            if far < 2.6 {
                let push = (2.6 - far).min(2.2 * s.dt);
                self.spot = [self.spot[0] + du / far * push, self.spot[1] + dv / far * push];
            }
        }
    }

    /// Passes the time at a table, on a bench or on their feet. Gives where they look.
    fn linger(&mut self, s: &Scene, stirs: &mut Stirs) -> f64 {
        self.mood -= s.dt;
        if self.mood <= 0.0 {
            let (r, meal) = (self.dice(), self.bites > 0);
            let quiet = s.speaker.is_none();
            (self.doing, self.mood) = if meal && r < 0.68 {
                self.bites -= 1;
                if r < 0.3 { stirs.add(Stir::Crockery, self.at, 0.3) }
                (Activity::Eat, self.between(11.0, 24.0))
            } else if s.company && r < if quiet { 0.9 } else { 0.22 } && self.role != Role::Child {
                if self.luck * 7.0 % 1.0 < 0.5 && r < 0.12 { stirs.add(Stir::Laugh, self.at, 0.5) }
                (Activity::Talk, self.between(5.0, 13.0))
            } else if !meal && self.sips > 0 && r < 0.86 {
                self.sips -= 1;
                if r < 0.25 { stirs.add(Stir::Glass, self.at, 0.35) }
                (Activity::Drink, self.between(9.0, 19.0))
            } else if r < 0.6 || s.company && !quiet {
                (Activity::Wait, self.between(4.0, 11.0))
            } else {
                (Activity::LookAround, self.between(8.0, 20.0))
            };
            let handy = self.dice();
            self.holds = match self.doing {
                Activity::Eat => Some(Held::Plate),
                Activity::Drink => Some(Held::Glass),
                Activity::Talk | Activity::LookAround if self.sips > 0 && handy < 0.55 => Some(Held::Glass),
                Activity::Wait if !s.company && handy < 0.5 => Some(Held::Phone),
                _ => None,
            };
        }
        match s.speaker {
            Some([u, v]) if self.doing != Activity::Eat && self.doing != Activity::LookAround => clamp(wrap((u - self.spot[0]).atan2(v - self.spot[1]) - self.turn), -1.1, 1.1),
            _ => 0.0,
        }
    }
}

/// Whether there is a table in front of a seat.
fn has_table(e: &Establishment, nook: usize) -> bool {
    let k = &e.nooks[nook];
    let (sn, cs) = k.turn.sin_cos();
    k.use_ == NookUse::Seat && e.furniture.iter().any(|f| f.what == world::Furniture::Table && (f.u - k.u - sn * 0.85).hypot(f.v - k.v - cs * 0.85) < 0.5)
}

/// Steps from one place of the layout to another, along the aisles and across the road where that is the way to the deck.
/// `sway` keeps people from walking in each other's footsteps.
pub(super) fn route(e: &Establishment, from: [f64; 2], to: [f64; 2], sway: f64, plan: &mut VecDeque<Step>) {
    let over = |p: [f64; 2]| e.deck.is_some_and(|d| p[1] > d.v[0] - 0.8);
    let aisle = e.aisle + sway * 0.35;
    let mut go = |p: [f64; 2]| plan.push_back(Step::WalkTo(p));
    let Some(d) = e.deck.filter(|_| over(from) || over(to)) else {
        // Straight there if it is just a few steps.
        if (from[0] - to[0]).hypot(from[1] - to[1]) > 1.6 {
            go([from[0], aisle]);
            go([to[0], aisle]);
        }
        go(to);
        return;
    };
    let gate = d.gate + sway * 0.4;
    let walk = d.aisle + sway * 0.25;
    let (near, far) = (e.aside - e.paved - 0.45, e.aside + e.paved + 0.4);
    match (over(from), over(to)) {
        (true, true) => {
            go([from[0], walk]);
            go([to[0], walk]);
        }
        (false, _) => {
            go([from[0], aisle]);
            go([gate, aisle]);
            go([gate, near]);
            plan.push_back(Step::Cross([gate, far]));
            plan.push_back(Step::WalkTo([gate, walk]));
            plan.push_back(Step::WalkTo([to[0], walk]));
        }
        (true, false) => {
            go([from[0], walk]);
            go([gate, walk]);
            go([gate, far]);
            plan.push_back(Step::Cross([gate, near]));
            plan.push_back(Step::WalkTo([gate, aisle]));
            plan.push_back(Step::WalkTo([to[0], aisle]));
        }
    }
    plan.push_back(Step::WalkTo(to));
}

/// The place beside a seat that somebody walks to before they sit down.
pub(super) fn approach(e: &Establishment, nook: usize) -> [f64; 2] {
    if e.nooks[nook].seat > 0.0 { Somebody::beside(e, nook) } else { [e.nooks[nook].u, e.nooks[nook].v] }
}

impl Somebody {
    /// Begins a new plan from the start.
    pub(super) fn restart(&mut self) {
        self.clock = 0.0;
    }

    /// Something has been put in front of them.
    pub(super) fn wake_up(&mut self) {
        self.mood = self.mood.min(0.4 + 2.0 * self.luck);
    }
}
