//! Who is at the places beside the road, and what they are up to. `world` says what a place is like; this fills it with
//! people for as long as somebody is near enough to notice.
//!
//! Three things keep it cheap. Far away a place is nothing but [`Establishment::demand`], which can be asked for any hour.
//! Once somebody comes within `WAKES` metres it is filled at once, out of sight, as it would be at that hour, and from then
//! on it lives. And beyond `CALM` metres its people only move in every fourth tick.
//!
//! For later: a player on foot can ask [`Hospitality::nearest`] what a place offers, take a free seat like anybody else,
//! and be served as a party of one. Money, talk and jobs hang on [`Party`] and on the staff.
mod guests;

pub use guests::{Activity, Held, Role, Somebody, Step};

use super::road_traffic::{Being, RoadTraffic};
use crate::clock::STEP_SECONDS;
use crate::traffic::VehicleName;
use crate::world::SimWorld;
use guests::{approach, ground, route, News, Scene};
use std::f64::consts::PI;
use std::sync::Arc;
use world::{establishments_of, hash2, Around, Establishment, Land, NookUse, Vec3};

/// Most people at all places that are awake.
pub const MOST_GUESTS: usize = 72;
/// Metres at which a place comes to life, out of sight, and at which it is forgotten.
const WAKES: f64 = 470.0;
const SLEEPS: f64 = 600.0;
/// Metres beyond which people think and move less often, and how many ticks lie between.
const CALM: f64 = 130.0;
const RARELY: i32 = 4;
/// Metres at which nobody can make out a person.
const UNSEEN: f64 = 215.0;
/// Share of the drivers who fancy it that really stop, when a place is as busy as it gets.
const CALLS: f64 = 0.6;

/// Things that can be heard once at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stir {
    Chair,
    Crockery,
    Glass,
    Laugh,
    Door,
    EngineStart,
    EngineStop,
}

/// What was heard since somebody last listened, in the world.
#[derive(Clone, Debug, Default)]
pub struct Stirs(pub Vec<(Stir, Vec3, f64)>);

impl Stirs {
    fn add(&mut self, stir: Stir, at: Vec3, strength: f64) {
        if self.0.len() < 32 {
            self.0.push((stir, at, strength));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// On the way to their seats, and there until they have had enough.
    Here,
    /// On the way back.
    Leaving,
    /// All aboard, waiting for a gap in the traffic.
    Away,
}

/// People who came together.
#[derive(Clone, Debug)]
pub struct Party {
    pub place: usize,
    /// What they came in, by its number in the traffic. Without one they are on foot.
    pub vehicle: Option<usize>,
    pub members: Vec<usize>,
    pub stage: Stage,
    /// Whether they eat, or only have tea.
    pub meal: bool,
    /// Seconds until they go, once they are served.
    pub left: f64,
    pub served: bool,
    /// Seconds until somebody takes their order, and whether a waiter is on the way.
    order: f64,
    waiter: Option<usize>,
    aboard: usize,
    silent: bool,
    age: f64,
}

/// One place that is awake or asleep.
pub struct House {
    pub e: Establishment,
    pub awake: bool,
    /// How many visitors it can expect now, as a share of its seats.
    pub demand: f64,
    staff: Vec<usize>,
    /// Which nooks are taken.
    taken: Vec<bool>,
    /// Seconds until somebody may come on foot.
    next: f64,
    far: f64,
}

/// What a place sounds like from a little way off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mood {
    pub guests: usize,
    /// How many talk right now.
    pub talking: usize,
    pub cooking: bool,
}

pub struct Hospitality {
    land: Arc<Land>,
    pub houses: Vec<House>,
    pub people: Vec<Somebody>,
    pub parties: Vec<Option<Party>>,
    /// Whoever listens takes these.
    pub stirs: Stirs,
    tick: i32,
    luck: i32,
    trucks: Vec<[f64; 2]>,
}

impl Hospitality {
    pub fn new(land: Arc<Land>, flow: &mut RoadTraffic, seed: i32) -> Self {
        let places = establishments_of(&land);
        for e in places {
            flow.register_parking(e.id, e.road, e.side, &e.spaces);
        }
        let houses = places.iter().map(|e| House { e: e.clone(), awake: false, demand: 0.0, staff: Vec::with_capacity(6), taken: vec![false; e.nooks.len()], next: 0.0, far: f64::INFINITY }).collect();
        Self { houses, people: vec![Somebody::default(); if places.is_empty() { 0 } else { MOST_GUESTS }], parties: vec![None; 24], stirs: Stirs::default(), tick: 0, luck: seed, trucks: Vec::with_capacity(4), land }
    }

    /// The place that is nearest to somewhere, and how far it is.
    pub fn nearest(&self, x: f64, z: f64) -> Option<(&House, f64)> {
        self.houses.iter().map(|h| (h, (h.e.x - x).hypot(h.e.z - z))).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// How many visitors a place has, not counting those who run it.
    pub fn guests(&self, place: usize) -> usize {
        self.parties.iter().flatten().filter(|p| p.place == place && p.stage != Stage::Away).map(|p| p.members.len()).sum()
    }

    pub fn mood(&self, place: usize) -> Mood {
        let mut m = Mood::default();
        for p in self.people.iter().filter(|p| p.used && p.here && p.place == place) {
            m.guests += usize::from(!p.role.is_staff());
            m.talking += usize::from(p.doing == Activity::Talk);
            m.cooking |= p.role == Role::Cook && p.doing == Activity::Work;
        }
        m
    }

    /// Forgets everybody, for somebody who is suddenly somewhere else, and fills the places around there.
    pub fn settle(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, hour: f64, rain: f64, snow: f64) {
        for k in 0..self.houses.len() {
            self.sleep(k);
        }
        self.mind(sim, flow, hour, rain, snow);
    }

    fn focus(&self, sim: &SimWorld, flow: &RoadTraffic) -> (f64, f64) {
        flow.focus.unwrap_or_else(|| {
            let p = sim.trucks[0].position(&sim.physics);
            (p.x + sim.origin.0, p.z + sim.origin.1)
        })
    }

    fn dice(&mut self) -> f64 {
        self.luck = self.luck.wrapping_add(1);
        hash2(self.luck, 31, 983)
    }

    // --- Waking and sleeping ----------------------------------------------------------------------------------------

    /// Looks at the clock and the weather, and at how far away everybody is.
    fn mind(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, hour: f64, rain: f64, snow: f64) {
        let (x, z) = self.focus(sim, flow);
        for k in 0..self.houses.len() {
            let h = &mut self.houses[k];
            h.far = (h.e.x - x).hypot(h.e.z - z);
            let around = Around { bustle: flow.bustle, settled: self.land.settled(h.e.x, h.e.z), rain, snow };
            h.demand = h.e.demand(hour, around);
            if h.awake && h.far > SLEEPS {
                self.sleep(k);
            } else if !h.awake && h.far < WAKES {
                self.wake(k, sim, flow, rain + snow > 0.1);
            }
            self.advertise(k, flow);
            if self.houses[k].awake {
                self.staff_up(k, flow, hour);
            }
        }
    }

    /// Tells drivers how tempting a place is.
    fn advertise(&self, k: usize, flow: &mut RoadTraffic) {
        let h = &self.houses[k];
        let room = h.taken.iter().zip(&h.e.nooks).filter(|(t, n)| !**t && n.use_ == NookUse::Seat).count();
        let wish = if h.awake && room > 1 && self.guests(k) as f64 <= h.demand * h.e.seats() as f64 + 2.0 { h.demand * CALLS } else { 0.0 };
        let appeal = h.e.kind.habits().appeal;
        for b in flow.berths().iter_mut().filter(|b| b.place == h.e.id) {
            b.draw = appeal.map(|a| a * wish);
            // The model of a motorcycle has its rider on it, who cannot get off.
            b.draw[5] = 0.0;
        }
    }

    fn sleep(&mut self, k: usize) {
        for p in self.people.iter_mut().filter(|p| p.used && p.place == k) {
            p.end();
        }
        for p in &mut self.parties {
            if p.as_ref().is_some_and(|p| p.place == k) {
                *p = None;
            }
        }
        let h = &mut self.houses[k];
        h.awake = false;
        h.staff.clear();
        h.taken.fill(false);
    }

    /// Fills a place as though everybody had been there for a while.
    fn wake(&mut self, k: usize, sim: &mut SimWorld, flow: &mut RoadTraffic, wet: bool) {
        self.houses[k].awake = true;
        self.houses[k].next = 6.0;
        self.advertise(k, flow);
        let (demand, seats, id) = (self.houses[k].demand, self.houses[k].e.seats() as f64, self.houses[k].e.id);
        let wanted = (demand * seats * (0.85 + 0.3 * self.dice())).round() as usize;
        let spaces: Vec<u32> = flow.berths().iter().filter(|b| b.place == id).map(|b| b.id).collect();
        for berth in spaces {
            // Whoever has stood there since the place was last awake is still inside.
            let there = flow.vehicles.iter().position(|v| v.here && v.berth() == Some(berth) && v.parked());
            let fancies = demand > 0.0 && self.dice() < (demand * 1.15).min(0.88) && self.guests(k) + 1 < wanted.max(2);
            let luck = self.dice();
            let vehicle = there.or_else(|| if fancies { flow.park(sim, berth, luck) } else { None });
            if let Some(v) = vehicle {
                self.welcome(k, Some(v), flow, wet, true);
            }
        }
        for _ in 0..12 {
            if self.guests(k) >= wanted || !self.welcome(k, None, flow, wet, true) {
                break;
            }
        }
    }

    /// Cooks and waiters come to work, and go home when the last guests have left.
    fn staff_up(&mut self, k: usize, flow: &RoadTraffic, hour: f64) {
        let open = self.houses[k].e.is_open(hour);
        if !open {
            if self.guests(k) == 0 {
                for i in std::mem::take(&mut self.houses[k].staff) {
                    let e = &self.houses[k].e;
                    let p = &mut self.people[i];
                    p.plan.clear();
                    p.plan.push_back(Step::Take(None));
                    let (from, sway) = (p.spot, p.luck * 2.0 - 1.0);
                    let far = if p.luck < 0.5 { -34.0 } else { 34.0 };
                    route(e, from, [far, e.aisle], sway, &mut p.plan);
                    p.plan.push_back(Step::Leave);
                    self.free_nook(k, i);
                }
            }
            return;
        }
        if !self.houses[k].staff.is_empty() {
            return;
        }
        let near = self.watched(flow, self.houses[k].e.x, self.houses[k].e.y, self.houses[k].e.z);
        let posts: Vec<usize> = (0..self.houses[k].e.nooks.len()).filter(|&n| matches!(self.houses[k].e.nooks[n].use_, NookUse::Cook | NookUse::Serve)).collect();
        for n in posts {
            let Some(i) = self.somebody() else { return };
            let nook = self.houses[k].e.nooks[n];
            let role = if nook.use_ == NookUse::Cook { Role::Cook } else { Role::Waiter };
            let luck = hash2(self.houses[k].e.seed, n as i32, 985);
            // The same faces every day.
            let woman = role == Role::Cook && hash2(self.houses[k].e.seed, n as i32, 986) < 0.35;
            let e = &self.houses[k].e;
            let p = &mut self.people[i];
            p.begin(role, woman, luck, [nook.u, nook.v], nook.turn);
            p.place = k;
            if near {
                // The first one of the day unlocks the door while somebody watches: they come along the road.
                p.spot = [if luck < 0.5 { -58.0 } else { 58.0 }, e.aside - e.paved - 0.75];
                route(e, p.spot, [nook.u, nook.v], luck * 2.0 - 1.0, &mut p.plan);
                p.plan.push_back(Step::Face(nook.turn));
            } else {
                p.settle(e, &self.land, n);
            }
            p.at = ground(e, &self.land, p.spot);
            p.was = p.at;
            p.nook = Some(n);
            self.houses[k].taken[n] = true;
            self.houses[k].staff.push(i);
        }
    }

    // --- Coming and going -------------------------------------------------------------------------------------------

    /// Whether somebody looks at a place closely enough to see a person come out of nowhere.
    fn watched(&self, flow: &RoadTraffic, x: f64, y: f64, z: f64) -> bool {
        flow.gaze.is_some_and(|g| (x - g.eye.x).hypot(z - g.eye.z) < UNSEEN && !g.misses(&self.land, x, y, z))
    }

    fn somebody(&self) -> Option<usize> {
        self.people.iter().position(|p| !p.used)
    }

    fn free_nook(&mut self, k: usize, person: usize) {
        if let Some(n) = self.people[person].nook.take() {
            self.houses[k].taken[n] = false;
        }
    }

    /// Seats for so many people, together if that is possible. Fewer if there is not enough room.
    fn seats_for(&mut self, k: usize, count: usize, wet: bool) -> Vec<usize> {
        let shift = self.dice();
        let h = &self.houses[k];
        let mut tables: Vec<(u8, Vec<usize>, usize)> = Vec::new();
        for (n, nook) in h.e.nooks.iter().enumerate() {
            let sits = nook.use_ == NookUse::Seat || nook.use_ == NookUse::Stand && count == 1;
            if !sits || wet && !nook.covered {
                continue;
            }
            let at = tables.iter().position(|t| t.0 == nook.table).unwrap_or_else(|| {
                tables.push((nook.table, Vec::new(), 0));
                tables.len() - 1
            });
            if h.taken[n] { tables[at].2 += 1 } else { tables[at].1.push(n) }
        }
        let mut out = Vec::with_capacity(count);
        while out.len() < count {
            let left = count - out.len();
            // A table of one's own that is just large enough, then any with room, and strangers' tables last.
            let score = |t: &(u8, Vec<usize>, usize)| {
                let fits = t.1.len() as f64 - left as f64;
                hash2(i32::from(t.0), (shift * 1e4) as i32, 987) * 1.5 + t.2 as f64 * 2.5 + if fits < 0.0 { -fits * 2.0 } else { fits * 0.6 }
            };
            let Some(best) = tables.iter().enumerate().filter(|(_, t)| !t.1.is_empty()).min_by(|a, b| score(a.1).total_cmp(&score(b.1))).map(|(i, _)| i) else { break };
            let table = &mut tables[best];
            let n = left.min(table.1.len());
            out.extend(table.1.drain(..n));
        }
        out
    }

    /// Lets a party in, out of a vehicle that has parked or on foot. `settled` has them sit there already.
    fn welcome(&mut self, k: usize, vehicle: Option<usize>, flow: &RoadTraffic, wet: bool, settled: bool) -> bool {
        let Some(slot) = self.parties.iter().position(Option::is_none) else { return false };
        let name = vehicle.map(|v| flow.vehicles[v].name);
        let (r, q) = (self.dice(), self.dice());
        let family = matches!(name, Some(VehicleName::Car | VehicleName::Jeep)) && q < 0.45;
        let count = match name {
            Some(VehicleName::Bus) => 4 + (r * 2.99) as usize,
            Some(VehicleName::Lorry | VehicleName::Pickup) => 1 + usize::from(r < 0.55),
            Some(_) => if family { 3 + usize::from(r < 0.5) } else { 2 + usize::from(r < 0.3) },
            None => 1 + (r * r * 2.99) as usize,
        };
        let seats = self.seats_for(k, count, wet);
        if vehicle.is_none() && seats.len() < count {
            return false;
        }
        let side = self.dice();
        if vehicle.is_none() && !settled {
            // Nobody comes out of nowhere.
            let e = &self.houses[k].e;
            let p = ground(e, &self.land, [if side < 0.5 { -58.0 } else { 58.0 }, e.aside - e.paved - 0.75]);
            if self.watched(flow, p.x, p.y, p.z) {
                return false;
            }
        }
        let meal = self.houses[k].e.kind.habits().services.contains(&world::Service::Food) && self.dice() < if name == Some(VehicleName::Bus) { 0.8 } else { 0.55 };
        let mut members = Vec::with_capacity(count);
        for m in 0..count {
            let Some(i) = self.somebody() else { break };
            let (luck, w, c) = (self.dice(), self.dice(), self.dice());
            let role = match name {
                Some(VehicleName::Lorry) => Role::Driver,
                Some(VehicleName::Pickup) => if m == 0 { Role::Driver } else { Role::Local },
                Some(VehicleName::Bus) => if m == 0 { Role::Driver } else if c < 0.55 { Role::Tourist } else { Role::Local },
                Some(_) if family && m >= 2 => Role::Child,
                Some(_) => if q < 0.8 { Role::Tourist } else { Role::Local },
                None => Role::Local,
            };
            let woman = role != Role::Driver && if family && m < 2 { m == 1 } else { w < 0.46 };
            let e = &self.houses[k].e;
            let sway = luck * 2.0 - 1.0;
            let p = &mut self.people[i];
            p.begin(role, woman, luck, [0.0, e.aisle], 0.0);
            (p.place, p.party) = (k, Some(slot));
            // Without a seat they stretch their legs beside the vehicle.
            let seat = seats.get(m).copied();
            if let Some(n) = seat {
                p.nook = Some(n);
                self.houses[k].taken[n] = true;
            }
            let e = &self.houses[k].e;
            if settled && seat.is_some() {
                p.settle(e, &self.land, seat.unwrap_or(0));
                p.plan.push_back(Step::Linger);
            } else {
                match vehicle {
                    Some(v) => {
                        let (inside, door, around) = door(e, &flow.vehicles[v].being, name, m);
                        p.spot = inside;
                        p.plan.push_back(Step::Inside(1.6 + 1.3 * m as f64 + 1.2 * luck));
                        p.plan.push_back(Step::Alight(door));
                        around.into_iter().flatten().for_each(|a| p.plan.push_back(Step::WalkTo(a)));
                        // A stretch after the bends.
                        p.plan.push_back(Step::Do(Activity::Stand, 0.6 + 2.6 * w));
                        if around[0].is_some() { p.spot = inside }
                        let from = around.into_iter().flatten().last().unwrap_or(door);
                        finish(e, p, from, seat, sway);
                    }
                    None => {
                        let far = if side < 0.5 { -58.0 - 1.1 * m as f64 } else { 58.0 + 1.1 * m as f64 };
                        p.spot = [far, e.aside - e.paved - 0.75 - 0.5 * (m % 2) as f64];
                        finish(e, p, p.spot, seat, sway);
                    }
                }
                p.at = ground(e, &self.land, p.spot);
                p.was = p.at;
                p.here = vehicle.is_none();
            }
            members.push(i);
        }
        if members.is_empty() {
            return false;
        }
        // Tea takes a few minutes, and a meal twice that.
        let whole = if meal { 230.0 + 200.0 * self.dice() } else { 100.0 + 130.0 * self.dice() };
        let left = if settled { whole * (0.08 + 0.92 * self.dice()) } else { whole };
        let order = 5.0 + 14.0 * self.dice();
        let party = Party { place: k, vehicle, members, stage: Stage::Here, meal, left, served: false, order, waiter: None, aboard: 0, silent: settled, age: if settled { 99.0 } else { 0.0 } };
        if settled {
            self.serve(&party.members, meal, left / whole);
        }
        self.parties[slot] = Some(Party { served: settled, ..party });
        true
    }

    /// Puts food and tea in front of people. `share` is how much of it they have not had yet.
    fn serve(&mut self, members: &[usize], meal: bool, share: f64) {
        for &i in members {
            let p = &mut self.people[i];
            p.bites = if meal { (7.0 * share).round() as i32 } else { 0 };
            p.sips = (6.0 * share).ceil() as i32;
        }
    }

    /// Has everybody get up and go.
    fn call_away(&mut self, slot: usize, flow: &RoadTraffic, wet: bool) {
        let Some(party) = self.parties[slot].as_mut() else { return };
        party.stage = Stage::Leaving;
        let (k, vehicle) = (party.place, party.vehicle);
        // It may have been rammed or towed meanwhile, and then they walk.
        let ride = vehicle.filter(|&v| flow.vehicles[v].here && flow.vehicles[v].parked());
        party.vehicle = ride;
        let members = party.members.clone();
        let e = &self.houses[k].e;
        // One of them, or two, want another look at the hills first.
        let view = (0..e.nooks.len()).find(|&n| e.nooks[n].use_ == NookUse::Look && !self.houses[k].taken[n]);
        for (m, &i) in members.iter().enumerate() {
            let p = &mut self.people[i];
            let late = p.dice();
            let sway = p.luck * 2.0 - 1.0;
            p.plan.retain(|s| matches!(s, Step::Linger));
            if p.plan.is_empty() {
                p.plan.push_back(Step::Do(Activity::Stand, 0.2));
            }
            p.plan.push_back(Step::Do(Activity::Wait, 0.3 + 1.1 * m as f64 + 2.0 * late));
            p.plan.push_back(Step::Rise);
            let mut from = p.nook.map_or(p.spot, |n| approach(e, n));
            if let Some(n) = view.filter(|_| !wet && m < 2 && late < 0.42) {
                let look = e.nooks[n];
                let to = [look.u + 0.8 * m as f64, look.v];
                route(e, from, to, sway, &mut p.plan);
                p.plan.push_back(Step::Face(look.turn));
                p.plan.push_back(Step::Do(Activity::LookAround, 14.0 + 24.0 * late));
                from = to;
            }
            match ride {
                Some(v) => {
                    let (inside, at, around) = door(e, &flow.vehicles[v].being, Some(flow.vehicles[v].name), m);
                    let first = around.into_iter().flatten().last().unwrap_or(at);
                    route(e, from, first, sway, &mut p.plan);
                    around.into_iter().flatten().rev().skip(1).for_each(|a| p.plan.push_back(Step::WalkTo(a)));
                    if around[0].is_some() { p.plan.push_back(Step::WalkTo(at)) }
                    p.plan.push_back(Step::Board(inside));
                }
                None => {
                    let far = if members[0] % 2 == 0 { -34.0 } else { 34.0 };
                    route(e, from, [far, e.aisle], sway, &mut p.plan);
                    p.plan.push_back(Step::Leave);
                }
            }
        }
    }

    // --- Every tick -------------------------------------------------------------------------------------------------

    /// Lets everybody live on for one tick. Call it after `Wayfarers::step`, whose list of people on the road it adds to.
    pub fn step(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, hour: f64, rain: f64, snow: f64) {
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 60 == 1 {
            self.mind(sim, flow, hour, rain, snow);
        }
        let wet = rain + snow > 0.1;
        for k in 0..self.houses.len() {
            if !self.houses[k].awake {
                continue;
            }
            let calm = self.houses[k].far > CALM;
            if calm && (self.tick + k as i32) % RARELY != 0 {
                // Traffic rebuilds its list every tick, even when guests walk at a lower update rate.
                self.report(k, flow);
                continue;
            }
            let dt = STEP_SECONDS * if calm { f64::from(RARELY) } else { 1.0 };
            self.keep_house(k, flow, dt, wet);
            self.live(k, flow, dt);
            self.report(k, flow);
        }
    }

    /// Notices who has parked, who waits for tea and who has had enough.
    fn keep_house(&mut self, k: usize, flow: &mut RoadTraffic, dt: f64, wet: bool) {
        let id = self.houses[k].e.id;
        for v in 0..flow.vehicles.len() {
            let car = &flow.vehicles[v];
            if car.here && car.parked() && car.halt.and_then(|h| h.visit).is_some_and(|visit| visit.place == id) && !self.parties.iter().flatten().any(|p| p.vehicle == Some(v)) {
                self.welcome(k, Some(v), flow, wet, false);
            }
        }
        for slot in 0..self.parties.len() {
            let Some(p) = self.parties[slot].as_mut().filter(|p| p.place == k) else { continue };
            p.age += dt;
            if let Some(car) = p.vehicle.map(|v| &flow.vehicles[v]) {
                let silent = car.silent();
                if silent != p.silent {
                    let at = Vec3::new(car.being.x, car.being.y, car.being.z);
                    self.stirs.add(if silent { Stir::EngineStop } else { Stir::EngineStart }, at, 0.8);
                    p.silent = silent;
                }
            }
            match p.stage {
                Stage::Here => {
                    let seated = p.members.iter().all(|&i| matches!(self.people[i].plan.front(), Some(Step::Linger)));
                    if p.served {
                        p.left -= dt;
                        // Whoever sits in the rain does not wait for the bill.
                        let soaked = wet && p.members.iter().any(|&i| self.people[i].nook.is_some_and(|n| !self.houses[k].e.nooks[n].covered));
                        if p.left <= 0.0 || soaked && p.left > 12.0 && p.age > 8.0 && self.tick % 240 < RARELY {
                            self.call_away(slot, flow, wet);
                        }
                    } else if seated || p.age > 45.0 {
                        p.order -= dt;
                        if p.order <= 0.0 && p.waiter.is_none() {
                            self.send_waiter(k, slot);
                        }
                    }
                    // Even if nobody ever brings anything.
                    if self.parties[slot].as_ref().is_some_and(|p| p.age > 240.0 && !p.served) {
                        self.call_away(slot, flow, wet);
                    }
                }
                Stage::Leaving => {
                    if let (Some(v), true) = (p.vehicle, p.aboard == p.members.len()) {
                        p.stage = Stage::Away;
                        for &i in &p.members {
                            self.people[i].end();
                        }
                        flow.release(v);
                    } else if p.members.iter().all(|&i| !self.people[i].used || self.people[i].party != Some(slot)) {
                        self.parties[slot] = None;
                    }
                }
                Stage::Away => {
                    if p.vehicle.is_none_or(|v| !flow.vehicles[v].here || flow.vehicles[v].berth().is_none()) {
                        self.parties[slot] = None;
                    }
                }
            }
        }
        // Now and then somebody comes on foot.
        self.houses[k].next -= dt;
        if self.houses[k].next <= 0.0 {
            self.houses[k].next = 9.0 + 22.0 * self.dice();
            let (demand, seats) = (self.houses[k].demand, self.houses[k].e.seats() as f64);
            if demand > 0.0 && (self.guests(k) as f64) < demand * seats * 0.7 {
                self.welcome(k, None, flow, wet, false);
            }
        }
    }

    /// Gives the round to a waiter who has nothing to do, on the right side of the road.
    fn send_waiter(&mut self, k: usize, slot: usize) {
        let Some(p) = &self.parties[slot] else { return };
        let h = &self.houses[k];
        let Some(n) = p.members.iter().find_map(|&i| self.people[i].nook) else {
            // Those who stand beside their vehicle bring their own.
            if let Some(p) = self.parties[slot].as_mut() { p.served = true }
            return;
        };
        let over = |v: f64| h.e.deck.is_some_and(|d| v > d.v[0] - 0.8);
        let to = h.e.nooks[n].from;
        let idle = h.staff.iter().copied().filter(|&i| {
            let w = &self.people[i];
            w.role == Role::Waiter && w.nook.is_some_and(|n| over(h.e.nooks[n].v) == over(to[1])) && matches!(w.plan.front(), None | Some(Step::Do(..))) && !w.plan.iter().any(|s| matches!(s, Step::Hand(_)))
        });
        let way = |i: usize| (self.people[i].spot[0] - to[0]).hypot(self.people[i].spot[1] - to[1]);
        let Some(i) = idle.min_by(|&a, &b| way(a).total_cmp(&way(b))) else { return };
        let post = h.e.nooks[self.people[i].nook.unwrap_or(0)];
        let table = [h.e.nooks[n].u - to[0], h.e.nooks[n].v - to[1]];
        let w = &mut self.people[i];
        let sway = w.luck * 2.0 - 1.0;
        w.plan.clear();
        w.plan.push_back(Step::Do(Activity::Work, 2.5));
        w.plan.push_back(Step::Take(Some(if p.meal { Held::Plate } else { Held::Kettle })));
        route(&h.e, [post.u, post.v], to, sway, &mut w.plan);
        w.plan.push_back(Step::Face(table[0].atan2(table[1])));
        w.plan.push_back(Step::Hand(slot));
        route(&h.e, to, [post.u, post.v], sway, &mut w.plan);
        w.plan.push_back(Step::Face(post.turn));
        w.restart();
        if let Some(p) = self.parties[slot].as_mut() { p.waiter = Some(i) }
    }

    fn live(&mut self, k: usize, flow: &RoadTraffic, dt: f64) {
        let Self { houses, people, parties, stirs, trucks, land, .. } = self;
        let e = &houses[k].e;
        let side = f64::from(e.side);
        trucks.clear();
        trucks.extend(flow.guests().iter().filter(|g| (g.x - e.x).hypot(g.z - e.z) < 90.0).map(|g| e.local(g.x, g.z)));
        let clear = |u: f64, seconds: f64| flow.may_cross(e.road, e.s() + side * u, seconds);
        let unseen = |p: Vec3| flow.gaze.is_none_or(|g| (p.x - g.eye.x).hypot(p.z - g.eye.z) > UNSEEN || g.misses(land, p.x, p.y, p.z));
        for i in 0..people.len() {
            if !people[i].used || people[i].place != k {
                continue;
            }
            let party = people[i].party.and_then(|s| parties[s].as_ref());
            let company = party.is_some_and(|p| p.members.len() > 1);
            // Whoever of them has been talking.
            let speaker = party.and_then(|p| p.members.iter().find(|&&m| m != i && people[m].here && people[m].doing == Activity::Talk)).map(|&m| people[m].spot);
            let scene = Scene { e, land, dt, clear: &clear, unseen: &unseen, trucks, leaving: party.is_none_or(|p| p.stage != Stage::Here), speaker, company };
            let mut p = std::mem::take(&mut people[i]);
            if p.plan.is_empty() {
                idle(&mut p, e);
            }
            let news = p.live(&scene, stirs);
            people[i] = p;
            match news {
                Some(News::Boarded) => {
                    if let Some(p) = people[i].party.and_then(|s| parties[s].as_mut()) { p.aboard += 1 }
                }
                Some(News::Served(slot)) => {
                    if let Some(p) = parties[slot].as_mut().filter(|p| p.waiter == Some(i)) {
                        p.served = true;
                        for &m in &p.members {
                            people[m].bites = if p.meal { 7 } else { 0 };
                            people[m].sips = 6;
                            people[m].wake_up();
                        }
                    }
                }
                Some(News::Gone) => people[i].end(),
                None => {}
            }
        }
        // Nobody keeps a seat that they have left.
        let taken = &mut houses[k].taken;
        taken.fill(false);
        for n in people.iter().filter(|p| p.used && p.place == k).filter_map(|p| p.nook) {
            taken[n] = true;
        }
    }

    /// Tells drivers who is on the road or at its edge.
    fn report(&self, k: usize, flow: &mut RoadTraffic) {
        let e = &self.houses[k].e;
        let side = f64::from(e.side);
        for p in self.people.iter().filter(|p| p.used && p.here && p.place == k) {
            let out = e.aside - p.spot[1];
            let in_yard = !e.parking_walls.is_empty() && p.spot[0].abs() > e.house[0][1] && out > e.paved;
            if out.abs() < e.paved + 0.25 || in_yard {
                flow.walkers.push(Being { road: e.road as i32, s: e.s() + side * p.spot[0], aside: side * out, speed: 0.0, half_length: 0.35, half_width: 0.3, x: p.at.x, y: p.at.y, z: p.at.z, ..Being::new(None) });
            }
        }
    }
}

/// Gives staff who have finished something the next small thing to do.
fn idle(p: &mut Somebody, e: &Establishment) {
    let (r, long) = (p.dice(), p.dice());
    let Some(n) = p.nook.filter(|_| p.role.is_staff()) else {
        p.plan.push_back(Step::Do(Activity::LookAround, 5.0 + 9.0 * long));
        return;
    };
    p.plan.push_back(Step::Face(e.nooks[n].turn + 0.4 * (long - 0.5)));
    let (what, holds, seconds) = match p.role {
        Role::Cook if r < 0.8 => (Activity::Work, None, 18.0 + 40.0 * long),
        Role::Cook if r < 0.9 => (Activity::Wait, Some(Held::Ladle), 4.0 + 6.0 * long),
        Role::Waiter if r < 0.4 => (Activity::Work, None, 8.0 + 14.0 * long),
        Role::Waiter if r < 0.6 => (Activity::Wait, Some(Held::Phone), 8.0 + 12.0 * long),
        _ => (Activity::LookAround, None, 5.0 + 9.0 * long),
    };
    p.plan.push_back(Step::Take(holds));
    p.plan.push_back(Step::Do(what, seconds));
}

/// The way to a seat, or a while beside the vehicle for those who found none.
fn finish(e: &Establishment, p: &mut Somebody, from: [f64; 2], seat: Option<usize>, sway: f64) {
    let Some(n) = seat else {
        let to = [from[0] + sway, from[1] - 0.7];
        p.plan.push_back(Step::WalkTo(to));
        p.plan.push_back(Step::Face(PI * sway));
        p.plan.push_back(Step::Linger);
        return;
    };
    route(e, from, approach(e, n), sway, &mut p.plan);
    p.plan.push_back(if e.nooks[n].seat > 0.0 { Step::Sit(n) } else { Step::Face(e.nooks[n].turn) });
    p.plan.push_back(Step::Linger);
}

type Around2 = [Option<[f64; 2]>; 2];

/// Where the `m`th of a party sits in a vehicle, where they stand once they are out, and the way round its nose for the
/// driver, who sits on the side of the road. All in the layout.
fn door(e: &Establishment, car: &Being, name: Option<VehicleName>, m: usize) -> ([f64; 2], [f64; 2], Around2) {
    let [u, v] = e.local(car.x, car.z);
    let (long, wide) = (car.half_length, car.half_width);
    // Nose-in bays put the driver on the +u side. Leave along the door
    // clearance and cross behind the bumper to the pedestrian aisle.
    if (car.hx * e.hx + car.hz * e.hz).abs() > 0.8 {
        let side = if m % 2 == 0 { 1. } else { -1. };
        let at = u + side * (long + 0.32);
        let row = v + if m < 2 { -0.24 } else { 0.56 };
        return ([u + side * (long - 0.35), row], [at, row], [Some([at, v + wide + 0.52]), None]);
    }
    let cab = matches!(name, Some(VehicleName::Lorry | VehicleName::Bus));
    if m == 0 {
        let at = u + long * if cab { 0.72 } else { 0.15 };
        let nose = u + long + 0.6;
        return ([at, v + wide - 0.45], [at, v + wide + 0.38], [Some([nose, v + wide + 0.3]), Some([nose, v - wide - 0.4])]);
    }
    let at = match (cab, m) {
        (true, _) => u + long * 0.72,
        (_, 1) => u + long * 0.15,
        _ => u - long * 0.22,
    };
    ([at, v - wide + 0.45], [at, v - wide - 0.45], [None, None])
}
