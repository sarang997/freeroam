//! Birds. They live by themselves around whoever looks: they feed, rest, soar, quarrel and sleep, and answer to what goes on.
//!
//! Like everything in this crate they know nothing of pictures. The game tells them once a frame what there is to see and
//! hear ([`Senses`]), and gets back where each one is ([`Birds::show`]) and what it had to say ([`Birds::events`]). They
//! never touch the physics, so the truck and the traffic behave the same with or without them.
mod flock;
pub mod haunts;
mod kinds;
#[cfg(test)]
mod tests;

pub use flock::{asleep, Bird, Flock, Glimpse, Mood, Stance};
pub use haunts::{Haunt, HauntKind, Haunts};
pub use kinds::{BirdKind, Nature, BIRD_KINDS};

use crate::journey::Gaze;
use glam::{DVec3, Quat, Vec3};
use std::sync::Arc;
use world::Land;

/// Seconds of one step of thought, and the most of them in one frame.
pub const STEP: f32 = 1. / 30.;
const MOST_STEPS: u32 = 4;
/// Flocks around whoever looks: those that live near the ground, and those of the sky.
const LOW_FLOCKS: usize = 7;
const HIGH_FLOCKS: usize = 2;
/// Birds altogether.
pub const MOST_BIRDS: usize = 240;

/// Something on wheels.
#[derive(Clone, Copy, Debug)]
pub struct Vehicle {
    pub at: DVec3,
    pub velocity: Vec3,
    pub running: bool,
}

/// A sudden noise. `loud` is 1 for the horn of a car.
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub at: DVec3,
    pub loud: f32,
}

/// What there is to notice in one frame.
#[derive(Clone, Copy)]
pub struct Senses<'a> {
    pub eye: DVec3,
    pub gaze: Option<Gaze>,
    /// How fast a free camera flies about. Nobody minds one that stands still.
    pub drift: Vec3,
    pub hour: f32,
    /// 0 to 1.
    pub wind: f32,
    pub clouds: f32,
    pub wet: f32,
    /// Real metres above which snow lies.
    pub snow: f32,
    pub vehicles: &'a [Vehicle],
    pub noises: &'a [Noise],
    /// Two ends of the roof of a truck that has stood silent for a while.
    pub perch: Option<(DVec3, DVec3)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Call,
    Alarm,
    /// So many took off at once.
    Wings(u32),
}

/// Something to be heard.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub kind: BirdKind,
    pub at: DVec3,
    pub what: What,
}

/// One bird as the picture needs it. +Z is its beak.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub kind: BirdKind,
    pub at: DVec3,
    pub turn: Quat,
    /// Wing beats in radians, how strong they are, and how far the wings are open.
    pub beat: f32,
    pub effort: f32,
    pub spread: f32,
    pub peck: f32,
    /// 1 while it stands on its feet, and how much it brakes before that.
    pub stands: f32,
    pub flare: f32,
    pub there: f32,
    pub luck: f32,
}

/// Quick random numbers. The same seed gives the same birds.
#[derive(Clone, Debug)]
pub struct Luck(u32);

impl Luck {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }
    /// From 0 to 1.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn ball(&mut self) -> Vec3 {
        Vec3::new(self.between(-1., 1.), self.between(-1., 1.), self.between(-1., 1.))
    }
}

/// Where a bird was a step ago.
#[derive(Clone, Copy)]
struct Before {
    at: DVec3,
    yaw: f32,
    beat: f32,
}

pub struct Birds {
    pub flocks: Vec<Flock>,
    /// What there was to hear since somebody last cleared it.
    pub events: Vec<Event>,
    pub haunts: Haunts,
    before: Vec<Vec<Before>>,
    owed: f32,
    next: u32,
    luck: Luck,
    eye: Option<DVec3>,
    /// Which way whoever looks is travelling.
    travel: Vec3,
    asks: f32,
    /// It is a new country, and its squares are still being made.
    arriving: bool,
}

impl Birds {
    pub fn new(land: Arc<Land>, seed: u32) -> Self {
        Self { flocks: vec![], events: vec![], haunts: Haunts::new(land), before: vec![], owed: 0., next: 1, luck: Luck::new(seed), eye: None, travel: Vec3::ZERO, asks: 0., arriving: true }
    }

    /// Birds around, and those in the air.
    pub fn count(&self) -> (usize, usize) {
        let all = self.flocks.iter().flat_map(|f| &f.birds);
        (all.clone().count(), all.filter(|b| !b.sits()).count())
    }

    /// Has the country around ready, with everybody in it.
    pub fn settle(&mut self, s: &Senses) {
        self.leave();
        self.haunts.follow(s.eye, true);
        self.arrive(s);
        self.eye = Some(s.eye);
    }

    fn leave(&mut self) {
        self.flocks.clear();
        self.before.clear();
        self.events.clear();
        (self.travel, self.arriving) = (Vec3::ZERO, true);
    }

    fn arrive(&mut self, s: &Senses) {
        for _ in 0..60 {
            self.populate(s, true);
        }
        self.remember();
        self.arriving = false;
    }

    /// Lets time pass. After a long way in one frame the country there is found lived in, as soon as it is known.
    pub fn update(&mut self, s: &Senses, dt: f32) {
        let cut = self.eye.is_some_and(|e| e.distance_squared(s.eye) > 250. * 250.);
        if cut {
            self.leave();
        } else if let (Some(e), true) = (self.eye, dt > 0.) {
            self.travel = self.travel.lerp((s.eye - e).as_vec3() / dt, (dt * 1.5).min(1.));
        }
        self.haunts.follow(s.eye, false);
        if self.arriving && self.haunts.ready(s.eye) {
            self.arrive(s);
        }
        self.eye = Some(s.eye);
        self.owed = (self.owed + dt).min(STEP * MOST_STEPS as f32);
        let mut first = true;
        while self.owed >= STEP {
            self.owed -= STEP;
            // A noise is heard once.
            let now = if first { *s } else { Senses { noises: &[], ..*s } };
            first = false;
            self.step(&now);
        }
        if first && !s.noises.is_empty() {
            // Between two steps nobody may miss it.
            self.owed = STEP;
            self.step(s);
            self.owed = 0.;
        }
    }

    fn remember(&mut self) {
        self.before.resize_with(self.flocks.len(), Vec::new);
        for (before, f) in self.before.iter_mut().zip(&self.flocks) {
            before.clear();
            before.extend(f.birds.iter().map(|b| Before { at: b.at, yaw: b.yaw, beat: b.beat }));
        }
    }

    fn step(&mut self, s: &Senses) {
        self.asks -= STEP;
        if self.asks < 0. {
            self.asks = 0.5;
            if !self.arriving {
                self.populate(s, false);
            }
        }
        self.remember();
        let others: Vec<Glimpse> = self.flocks.iter().map(Flock::glimpse).collect();
        for f in &mut self.flocks {
            f.step(s, &self.haunts, &others, &mut self.events);
        }
        // Nobody has listened for a while.
        if self.events.len() > 64 {
            self.events.drain(..32);
        }
    }

    /// Lets flocks go that are out of sight, and brings others where they are missed.
    fn populate(&mut self, s: &Senses, cut: bool) {
        let gone = |f: &Flock| f.there <= 0. && f.leaving;
        self.flocks.retain(|f| !gone(f));
        for f in &mut self.flocks {
            let far = f.middle().distance(s.eye) as f32;
            f.leaving = far > f.kind.nature().seen.max(330.) * 1.25;
        }
        let Some(here) = self.haunts.cell_at(s.eye) else { return };
        let high = self.flocks.iter().filter(|f| f.kind.raptor()).count();
        let low = self.flocks.len() - high;
        let raptors = high < HIGH_FLOCKS && self.luck.next() < 0.4;
        if (!raptors && low >= LOW_FLOCKS) || self.count().0 >= MOST_BIRDS {
            return;
        }
        let chances = BirdKind::ALL.map(|k| {
            let same = self.flocks.iter().filter(|f| f.kind == k).count() as f32;
            if k.raptor() == raptors { k.suits(here, s.snow) / (1. + same * 2.) } else { 0. }
        });
        let mut pick = self.luck.next() * chances.iter().sum::<f32>();
        let Some(kind) = BirdKind::ALL.into_iter().find(|k| {
            pick -= chances[*k as usize];
            pick < 0.
        }) else {
            return;
        };
        let n = kind.nature();
        let mut count = n.flock[0] + (self.luck.next() * (n.flock[1] - n.flock[0] + 1) as f32) as usize;
        if self.luck.next() > 0.85 && !kind.raptor() {
            // Now and then a big one.
            count = count * 3 / 2;
        }
        let count = count.min(MOST_BIRDS - self.count().0);
        if count == 0 {
            return;
        }
        let night = asleep(s.hour, 0.);
        let mut flock = Flock::new(self.next, kind, count, s.eye, Luck::new(self.next.wrapping_mul(7717).wrapping_add(self.luck.0)));

        // At home already, where nobody saw it come.
        let hunger = if night { 0. } else { flock.hunger };
        let claimed: Vec<_> = self.flocks.iter().filter_map(|f| f.haunt().map(|h| h.id)).collect();
        let (mut best, mut home) = (0.05, None);
        for h in self.haunts.all() {
            let (score, feed) = kind.likes(h.kind, h.food, hunger);
            if score <= 0.05 || (night && h.kind.ground()) || claimed.contains(&h.id) {
                continue;
            }
            let to = (h.at - s.eye).as_vec3();
            let far = to.length();
            // Along the way that is travelled there is most use for them.
            let ahead = to.dot(self.travel) / far.max(1.) * 0.05;
            let score = score * self.luck.between(0.3, 1.) * (1. + ahead).clamp(0.3, 1.8) / (1. + (far / 190.).powi(4));
            if score > best && far > if cut { 14. } else { 75. } && (cut || far > n.seen * 1.1 || s.gaze.is_some_and(|g| g.misses(self.haunts.land(), h.at.x, h.at.y, h.at.z))) {
                (best, home) = (score, Some((*h, feed)));
            }
        }
        if kind.raptor() && !night {
            // Those of the sky come in from far away, or are up there from the start.
            home = home.filter(|_| flock::thermals(s) < 0.3);
        }
        if let Some((haunt, feed)) = home {
            flock.visit(haunt, feed, &self.haunts);
            flock.settle();
            flock.there = if cut { 1. } else { 0. };
            // Everybody has been there for a while.
            flock.left *= self.luck.next();
        } else if !night {
            let angle = self.luck.between(0., std::f32::consts::TAU);
            let far = if cut && kind.raptor() { self.luck.between(60., 260.) } else { n.seen * 1.02 };
            let at = s.eye + (Vec3::new(angle.sin(), 0., angle.cos()) * far).as_dvec3();
            let y = self.haunts.top(at.x, at.z) + f64::from(self.luck.between(n.lift[0], n.lift[1]) * if n.span > 1. { 1.8 } else { 1. });
            flock = Flock::new(self.next, kind, count, DVec3::new(at.x, y, at.z), flock.luck);
            for b in &mut flock.birds {
                b.velocity = Vec3::new(-angle.sin(), 0., -angle.cos()) * n.pace[1];
                b.yaw = b.velocity.x.atan2(b.velocity.z);
            }
            flock.there = f32::from(cut);
        } else {
            return;
        }
        self.next += 1;
        self.before.push(flock.birds.iter().map(|b| Before { at: b.at, yaw: b.yaw, beat: b.beat }).collect());
        self.flocks.push(flock);
    }

    /// Every bird as it is between the last two steps.
    pub fn show(&self, out: &mut Vec<Shown>) {
        out.clear();
        let t = self.owed / STEP;
        for (f, before) in self.flocks.iter().zip(&self.before) {
            for (b, was) in f.birds.iter().zip(before) {
                let mut at = was.at.lerp(b.at, t.into());
                let sits = b.sits();
                let left = b.seat.distance(b.at) as f32;
                let (stands, flare) = match b.stance {
                    Stance::Sitting => (1., 0.),
                    Stance::Landing => ((1. - left / 1.6).clamp(0., 1.), (1. - left / 5.).clamp(0., 1.)),
                    Stance::Air => ((1. - b.aloft * 5.).clamp(0., 1.), 0.),
                };
                if sits && f.kind.nature().hops {
                    // Hops, not steps.
                    at.y += f64::from((left * 26.).sin().abs() * 0.035 * f32::from(left > 0.004));
                }
                let yaw = was.yaw + (b.yaw - was.yaw) * t;
                let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-b.pitch) * Quat::from_rotation_z(b.bank);
                out.push(Shown { kind: f.kind, at, turn, beat: was.beat + (b.beat - was.beat) * t, effort: b.effort, spread: b.spread, peck: b.peck, stands, flare, there: f.there, luck: b.luck });
            }
        }
    }
}
