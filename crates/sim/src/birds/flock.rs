//! The mind of a flock. No bird follows a script. Each one feels fear, sees the few neighbours around it and has a seat of
//! its own, and the flock as a whole is hungry, tired, curious or suspicious and weighs up where to go next.
use super::haunts::{Haunt, HauntId, HauntKind, Haunts, Shape};
use super::kinds::{BirdKind, Nature};
use super::{Event, Luck, Senses, What, STEP};
use glam::{DVec3, Vec3};
use std::f32::consts::{PI, TAU};

/// Neighbours that a bird in the air pays attention to. Starlings were found to follow about seven, however far they are.
const NEIGHBOURS: usize = 7;
/// Places where it was frightened, which a flock keeps in mind.
const MEMORY: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// Flying with the others.
    Air,
    /// On its way down to its own spot.
    Landing,
    Sitting,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    /// At a place, or on the way there: to feed, to rest or to sleep.
    Visit { haunt: Haunt, feed: bool },
    /// Round and round above a place, until it is safe to come down.
    Wheel { around: DVec3, reach: f32, spin: f32 },
    /// Carried up by warm air.
    Soar { around: DVec3, reach: f32, spin: f32, top: f64 },
    /// After another flock: crows after a kite, or a kite after small birds.
    Chase { flock: u32 },
}

#[derive(Clone, Debug)]
pub struct Bird {
    pub at: DVec3,
    pub velocity: Vec3,
    pub stance: Stance,
    /// Its own spot, and which way it looks there.
    pub seat: DVec3,
    pub facing: f32,
    /// 0 calm, 1 gone.
    pub fear: f32,
    /// Bold ones have more than 1.
    pub nerve: f32,
    /// Whether it took off in fright. One that only looks for a better seat alarms nobody.
    pub fled: bool,
    /// Seconds since it took off, and until it does the next small thing.
    pub aloft: f32,
    pub idle: f32,
    /// Seconds before it follows the others down or away.
    pub wait: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub bank: f32,
    /// Wing beats so far in radians, how hard it beats, and how far the wings are open.
    pub beat: f32,
    pub effort: f32,
    pub spread: f32,
    /// How low the head is, 0 to 1.
    pub peck: f32,
    /// How it turned out: size, shade and habits.
    pub luck: f32,
}

/// What others can see of a flock.
#[derive(Clone, Copy, Debug)]
pub struct Glimpse {
    pub id: u32,
    pub kind: BirdKind,
    pub at: DVec3,
    pub velocity: Vec3,
    /// Share in the air.
    pub aloft: f32,
    pub chases: Option<u32>,
    pub haunt: Option<HauntId>,
}

pub struct Flock {
    pub id: u32,
    pub kind: BirdKind,
    pub birds: Vec<Bird>,
    pub mood: Mood,
    /// Seconds left of what it is doing.
    pub left: f32,
    /// 0 fed, 1 starving.
    pub hunger: f32,
    /// 0 wild, 1 used to the traffic.
    pub trust: f32,
    /// How upset it is as a whole. Upset flocks fly fast and close together.
    pub alarm: f32,
    /// Where on a wire or ridge it gathers.
    pub along: f64,
    /// Where it was frightened, and how badly.
    pub dread: [(DVec3, f32); MEMORY],
    /// Seconds until it feels like a chase, and until it calls.
    pub spite: f32,
    pub voice: f32,
    /// Fades in, and out once it is to go.
    pub there: f32,
    pub leaving: bool,
    pub luck: Luck,
}

/// Whether birds sleep at an hour.
pub fn asleep(hour: f32, shift: f32) -> bool {
    !(5.4 + shift..18.7 + shift).contains(&hour)
}

/// How well the air carries: 0 at night and under cloud, 1 at noon in the sun.
pub fn thermals(s: &Senses) -> f32 {
    let day = ((s.hour - 8.) / 2.).clamp(0., 1.) * ((17.8 - s.hour) / 1.5).clamp(0., 1.);
    day * (1. - 0.75 * s.clouds) * (1. - 0.8 * s.wet)
}

fn heading(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0., yaw.cos())
}

/// The shorter way round.
fn swing(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

fn ease(rate: f32) -> f32 {
    1. - (-rate * STEP).exp()
}

fn limit(v: Vec3, most: f32) -> Vec3 {
    v.clamp_length_max(most)
}

impl Bird {
    pub fn new(at: DVec3, luck: &mut Luck) -> Self {
        let own = luck.next();
        Self { at, velocity: Vec3::ZERO, stance: Stance::Air, seat: at, facing: 0., fear: 0., nerve: luck.between(0.75, 1.25), fled: false, aloft: 9., idle: luck.between(0., 3.), wait: 0., yaw: 0., pitch: 0., bank: 0., beat: luck.between(0., TAU), effort: 1., spread: 1., peck: 0., luck: own }
    }

    pub fn sits(&self) -> bool {
        self.stance == Stance::Sitting
    }

    fn take_off(&mut self, away: Vec3, n: &Nature, luck: &mut Luck) {
        let push = Vec3::new(away.x, 0., away.z).normalize_or(heading(self.facing));
        self.velocity = push * n.pace[0] * 0.55 + Vec3::Y * luck.between(0.5, 0.9) * n.climb + luck.ball() * 0.8;
        self.stance = Stance::Air;
        (self.aloft, self.peck, self.fled) = (0., 0., self.fear > 1.);
    }
}

impl Flock {
    pub fn new(id: u32, kind: BirdKind, count: usize, at: DVec3, mut luck: Luck) -> Self {
        let apart = kind.nature().apart;
        let birds = (0..count).map(|_| Bird::new(at + (luck.ball() * apart * (count as f32).cbrt()).as_dvec3(), &mut luck)).collect();
        Self { id, kind, birds, mood: Mood::Wheel { around: at, reach: 25., spin: 1. }, left: 0., hunger: luck.next(), trust: luck.between(0.2, 0.6), alarm: 0., along: luck.next().into(), dread: [(DVec3::ZERO, 0.); MEMORY], spite: luck.between(10., 40.), voice: luck.between(1., 8.), there: 0., leaving: false, luck }
    }

    pub fn middle(&self) -> DVec3 {
        self.birds.iter().map(|b| b.at).sum::<DVec3>() / self.birds.len().max(1) as f64
    }

    pub fn aloft(&self) -> f32 {
        self.birds.iter().filter(|b| b.stance == Stance::Air).count() as f32 / self.birds.len().max(1) as f32
    }

    pub fn haunt(&self) -> Option<Haunt> {
        if let Mood::Visit { haunt, .. } = self.mood { Some(haunt) } else { None }
    }

    pub fn glimpse(&self) -> Glimpse {
        let n = self.birds.len().max(1) as f32;
        let chases = if let Mood::Chase { flock } = self.mood { Some(flock) } else { None };
        Glimpse { id: self.id, kind: self.kind, at: self.middle(), velocity: self.birds.iter().map(|b| b.velocity).sum::<Vec3>() / n, aloft: self.aloft(), chases, haunt: self.haunt().map(|h| h.id) }
    }

    /// Sends everybody to a place, each to a spot of its own.
    pub fn visit(&mut self, haunt: Haunt, feed: bool, haunts: &Haunts) {
        self.along = self.luck.between(0.12, 0.88).into();
        self.mood = Mood::Visit { haunt, feed };
        self.left = if feed { self.luck.between(25., 70.) } else { self.luck.between(20., 65.) };
        self.birds.iter_mut().for_each(|b| b.seat.y = f64::MAX);
        for i in 0..self.birds.len() {
            self.birds[i].wait = self.luck.next() * 1.5;
            self.seat(i, &haunt, haunts);
        }
    }

    /// Puts them there at once.
    pub fn settle(&mut self) {
        for b in &mut self.birds {
            (b.at, b.stance, b.velocity, b.yaw, b.spread, b.effort) = (b.seat, Stance::Sitting, Vec3::ZERO, b.facing, 0., 0.);
        }
        self.there = 1.;
    }

    /// Finds a free spot for one bird.
    fn seat(&mut self, i: usize, haunt: &Haunt, haunts: &Haunts) {
        let room = f64::from(self.kind.nature().room);
        let count = self.birds.len() as f64;
        let close = (count * room * 1.5).max(2.);
        let mut best = (f64::MIN, haunt.at, 0.);
        for _ in 0..14 {
            let r = [0; 3].map(|_| f64::from(self.luck.next()));
            let mut place = *haunt;
            if let Shape::Ground(reach) = &mut place.shape {
                // Big birds need more field than small ones.
                *reach = reach.max((count.sqrt() * room * 1.3) as f32);
            }
            let (at, facing) = place.spot(self.along, close, r);
            let free = self.birds.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, b)| b.seat.distance(at)).fold(f64::MAX, f64::min);
            if free > best.0 {
                best = (free, at, facing);
            }
            if free > room {
                break;
            }
        }
        let b = &mut self.birds[i];
        (b.seat, b.facing) = (best.1, best.2);
        if haunt.kind.ground() {
            b.seat.y = haunts.ground(b.seat.x, b.seat.z);
        }
    }

    /// One step of `STEP` seconds. `others` are all flocks, this one too.
    pub fn step(&mut self, s: &Senses, haunts: &Haunts, others: &[Glimpse], events: &mut Vec<Event>) {
        self.there = (self.there + if self.leaving { -STEP } else { STEP } * 0.8).clamp(0., 1.);
        self.left -= STEP;
        self.spite -= STEP;
        self.alarm = (self.alarm - 0.09 * STEP).max(0.);
        self.dread.iter_mut().for_each(|d| d.1 *= 1. - 0.008 * STEP);
        let feeding = matches!(self.mood, Mood::Visit { feed: true, .. }) && self.birds.iter().any(Bird::sits);
        self.hunger = (self.hunger + STEP * if feeding { -0.022 } else { 0.007 }).clamp(0., 1.);

        let me = self.glimpse();
        self.fear(s, others, &me, events);
        self.think(s, haunts, others, &me);
        self.speak(s, &me, events);

        let prey = if let Mood::Chase { flock } = self.mood { others.iter().find(|o| o.id == flock).copied() } else { None };
        // Everybody acts on what the others did a moment ago.
        let seen: Vec<(Vec3, Vec3, Stance)> = self.birds.iter().map(|b| ((b.at - me.at).as_vec3(), b.velocity, b.stance)).collect();
        for i in 0..self.birds.len() {
            match self.birds[i].stance {
                Stance::Sitting => self.sit(i, asleep(s.hour, 0.), haunts),
                Stance::Landing => self.land(i, haunts, &seen, &me),
                Stance::Air => self.fly(i, s, haunts, &seen, others, &me, prey.as_ref()),
            }
        }
    }

    /// What frightens each bird, how fear runs through the flock, and who takes off.
    fn fear(&mut self, s: &Senses, others: &[Glimpse], me: &Glimpse, events: &mut Vec<Event>) {
        let n = self.kind.nature();
        let calm = 1.4 - 0.75 * self.trust;
        let drowsy = if asleep(s.hour, 0.) { 0.45 } else { 1. };
        let near: Vec<_> = s.vehicles.iter().filter(|v| v.at.distance_squared(me.at) < 150. * 150.).collect();
        let harrier = others.iter().filter(|o| self.kind.prey() && o.kind == BirdKind::Kite || self.kind == BirdKind::Kite && o.kind == BirdKind::Crow && o.chases == Some(self.id)).filter(|o| o.aloft > 0. && o.at.distance_squared(me.at) < 90. * 90.).min_by(|a, b| a.at.distance_squared(me.at).total_cmp(&b.at.distance_squared(me.at)));
        let fled: Vec<Vec3> = self.birds.iter().filter(|b| b.stance == Stance::Air && b.fled && b.aloft < 0.7).map(|b| (b.at - me.at).as_vec3()).collect();
        let (mut gone, mut from) = (0, DVec3::ZERO);
        for i in 0..self.birds.len() {
            let b = &mut self.birds[i];
            let mut away = Vec3::ZERO;
            for v in &near {
                let to = (b.at - v.at).as_vec3();
                let speed = v.velocity.length();
                if speed < 0.5 && !v.running {
                    // Something that stands and is silent is part of the scenery.
                    continue;
                }
                // Height is worth more than distance.
                let far = Vec3::new(to.x, to.y * 1.7, to.z).length();
                let mut reach = n.wary * if speed < 0.5 { 0.4 } else { 1. };
                if speed > 0.5 {
                    // It leaves in time for something fast that comes its way, and lets the rest go by.
                    let way = v.velocity / speed;
                    let ahead = to.dot(way);
                    let miss = (to - way * ahead).length();
                    if ahead > 0. {
                        reach += speed * n.lead * (1. - (miss - 2.) / (n.wary * 0.9)).clamp(0., 1.);
                    }
                }
                let reach = reach * calm * drowsy / b.nerve;
                if far < reach {
                    b.fear += STEP * (2. + 9. * (1. - far / reach)) * if far < 3.5 { 6. } else { 1. };
                    away += to.normalize_or(Vec3::Y) / far.max(0.5);
                }
            }
            for noise in s.noises {
                let to = (b.at - noise.at).as_vec3();
                let far = to.length() / noise.loud.max(0.01);
                if far < 100. {
                    b.fear += (1.25 - far / 90.).max(0.) * calm * drowsy / b.nerve;
                    away += to.normalize_or(Vec3::Y) * 0.2;
                }
            }
            if let Some(h) = harrier {
                let to = (b.at - h.at).as_vec3();
                // A kite that only circles high up is watched. One that comes down is not waited for.
                let reach = if h.chases == Some(me.id) { 48. } else { 17. };
                if to.length() < reach {
                    b.fear += STEP * 4.5;
                    away += to.normalize_or(Vec3::Y) * 0.15;
                }
            }
            if b.sits() || b.stance == Stance::Landing {
                // Fear is catching: a neighbour that flies up says more than any engine.
                let own = (b.at - me.at).as_vec3();
                let caught: f32 = fled.iter().map(|p| (1. - p.distance(own) / (3. + n.span * 9.)).max(0.)).sum();
                b.fear += STEP * 5. * caught.min(3.) * (0.35 + 1.3 * b.luck) / b.nerve;
                if b.fear > 1. {
                    let near = b.sits();
                    b.take_off(away, n, &mut self.luck);
                    if near {
                        gone += 1;
                        from += b.at;
                    }
                }
            }
            b.fear = (b.fear - 0.4 * STEP).clamp(0., 1.3);
        }
        if gone > 0 {
            let at = from / f64::from(gone);
            events.push(Event { kind: self.kind, at, what: What::Wings(gone) });
            if self.alarm < 0.5 {
                events.push(Event { kind: self.kind, at, what: What::Alarm });
            }
            self.alarm = 1.;
        }
        let bold = s.noises.iter().any(|x| x.at.distance_squared(me.at) < 60. * 60.);
        // Whatever passes by and does no harm is soon taken for granted. Horns are not.
        let passing = near.iter().any(|v| v.velocity.length() > 2. && v.at.distance_squared(me.at) < 40. * 40.);
        self.trust = (self.trust + if bold { -0.2 * STEP * 30. } else if passing && self.alarm < 0.2 { 0.03 * STEP } else { 0. }).clamp(0., 1.);
    }

    /// Chooses what to do next.
    fn think(&mut self, s: &Senses, haunts: &Haunts, others: &[Glimpse], me: &Glimpse) {
        let n = self.kind.nature();
        let night = asleep(s.hour, f32::from(self.id as u8 % 8) * 0.06);
        if let Mood::Visit { haunt, .. } = self.mood {
            // Once a good part has fled, the place is given up and remembered.
            let lost = self.alarm > 0.7 && me.aloft > 0.4 && self.birds.iter().any(|b| b.fled && b.aloft < 2.);
            let gone = haunt.kind == HauntKind::Truck && s.perch.is_none();
            if lost || gone {
                let worst = (0..MEMORY).min_by(|a, b| self.dread[*a].1.total_cmp(&self.dread[*b].1)).unwrap_or(0);
                self.dread[worst] = (haunt.at, 1.);
                self.birds.iter_mut().for_each(|b| b.wait = 0.);
                for b in self.birds.iter_mut().filter(|b| b.stance != Stance::Air) {
                    // The rest see that they are alone.
                    b.fear = b.fear.max(0.8 + 0.3 * b.luck);
                }
                self.wheel(haunt.at, haunts);
                return;
            }
        }
        if let Mood::Chase { flock } = self.mood {
            let prey = others.iter().find(|o| o.id == flock);
            // Crows see it off. A kite misses more often than not, and gives up.
            if self.left > 0. && prey.is_some_and(|p| p.at.distance_squared(me.at) < 200. * 200. && p.aloft > 0.2 || self.kind == BirdKind::Kite && self.left > 6.) {
                return;
            }
            self.spite = self.luck.between(50., 140.);
            self.left = 0.;
        }
        let restless = matches!(self.mood, Mood::Visit { feed: true, .. }) && self.hunger < 0.05;
        if night {
            // Asleep in a tree already, or on the way to one.
            if self.haunt().is_some_and(|h| !h.kind.ground()) && self.alarm < 0.6 {
                return;
            }
            if matches!(self.mood, Mood::Wheel { .. }) && self.left > 0. {
                return;
            }
        } else {
            if self.spite < 0. && self.alarm < 0.3 && me.aloft + f32::from(self.kind == BirdKind::Crow) > 0.5 {
                self.spite = self.luck.between(6., 15.);
                let quarry = |o: &&Glimpse| match self.kind {
                    BirdKind::Crow => o.kind.raptor() && o.aloft > 0.5 && o.at.y - me.at.y < 90.,
                    BirdKind::Kite => o.kind.prey() && self.hunger > 0.4,
                    _ => false,
                } && o.at.distance_squared(me.at) < 170. * 170.;
                if let Some(o) = others.iter().filter(quarry).min_by(|a, b| a.at.distance_squared(me.at).total_cmp(&b.at.distance_squared(me.at))) {
                    self.mood = Mood::Chase { flock: o.id };
                    self.left = self.luck.between(9., 16.);
                    for b in &mut self.birds {
                        if b.stance != Stance::Air {
                            b.take_off((o.at - b.at).as_vec3(), n, &mut self.luck);
                        }
                    }
                    return;
                }
            }
            if self.left > 0. && !restless {
                return;
            }
        }
        if n.soars && !night && self.soar(s, haunts, me) {
            return;
        }
        // Some rounds together over the roofs, for no other reason than that they can.
        let play = match self.kind {
            BirdKind::Pigeon | BirdKind::Chough => 0.5,
            BirdKind::Parakeet | BirdKind::Sparrow => 0.3,
            _ => 0.15,
        };
        if !night && me.aloft < 0.5 && self.luck.next() < play * (1. - s.wet) {
            self.birds.iter_mut().for_each(|b| b.wait = b.luck * 1.6);
            self.wheel(me.at, haunts);
            return;
        }
        match self.choose(s, haunts, others, me, night) {
            Some((haunt, feed)) => {
                self.visit(haunt, feed, haunts);
                // They do not all go at once: the first few decide it for the rest.
                for b in &mut self.birds {
                    b.wait = b.luck * 2.2;
                }
            }
            None => self.wheel(me.at, haunts),
        }
    }

    fn wheel(&mut self, around: DVec3, haunts: &Haunts) {
        let n = self.kind.nature();
        let keen = if self.kind == BirdKind::Pigeon { 1.7 } else { 1. };
        self.left = self.luck.between(7., 14.) * keen;
        let lift = self.luck.between(n.lift[0], n.lift[1]);
        let y = haunts.top(around.x, around.z) + f64::from(lift);
        self.mood = Mood::Wheel { around: DVec3::new(around.x, y, around.z), reach: n.pace[1] * self.luck.between(1.5, 2.6), spin: if self.luck.next() < 0.5 { 1. } else { -1. } };
    }

    /// Looks for rising air, which there is most of above sunny ridges.
    fn soar(&mut self, s: &Senses, haunts: &Haunts, me: &Glimpse) -> bool {
        let n = self.kind.nature();
        // Choughs play in the wind.
        let lift = if self.kind == BirdKind::Chough { thermals(s).max(s.wind * 1.2) * 0.8 } else { thermals(s) };
        if self.luck.next() > lift * 1.25 || (self.kind == BirdKind::Chough && self.hunger > 0.5) {
            return false;
        }
        let mut best = (f64::MIN, me.at);
        for _ in 0..6 {
            let (angle, far) = (self.luck.between(0., TAU), self.luck.between(60., 330.));
            let at = me.at + (heading(angle) * far).as_dvec3();
            let off = at.distance(s.eye);
            // Close enough to be a companion of whoever travels below.
            let score = haunts.land().smooth_at(at.x, at.z) * 0.3 - (off - 190.).max(0.) * 0.6 + f64::from(self.luck.next()) * 40.;
            if score > best.0 {
                best = (score, at);
            }
        }
        let around = best.1;
        let top = haunts.top(around.x, around.z) + f64::from(self.luck.between(35., 80.) * (1. + n.span));
        self.mood = Mood::Soar { around, reach: 9. + n.span * self.luck.between(9., 14.), spin: if self.luck.next() < 0.5 { 1. } else { -1. }, top };
        self.left = self.luck.between(30., 80.);
        for b in &mut self.birds {
            b.wait = b.luck * 3.;
        }
        true
    }

    /// Weighs up every place around: what there is to eat, how far it is, who is there already, and what happened there.
    fn choose(&mut self, s: &Senses, haunts: &Haunts, others: &[Glimpse], me: &Glimpse, night: bool) -> Option<(Haunt, bool)> {
        let n = self.kind.nature();
        let hunger = if night { 0. } else { self.hunger };
        // Rain and storms send them under the leaves.
        let foul = (s.wet - 0.4).max(0.) + (s.wind - 0.6).max(0.);
        let own = self.haunt().map(|h| h.id);
        let mut best = (0.02, None);
        let truck = s.perch.map(|(a, b)| Haunt { id: (i32::MAX, 0, 0), kind: HauntKind::Truck, at: a.lerp(b, 0.5), shape: Shape::Line(a, b, 0.), food: 0.8 });
        for h in haunts.all().chain(&truck) {
            let (mut score, feed) = self.kind.likes(h.kind, h.food, hunger);
            if score <= 0. || others.iter().any(|o| o.id != self.id && o.haunt == Some(h.id)) {
                continue;
            }
            if night {
                score *= match h.kind {
                    HauntKind::Tree => 1.6,
                    HauntKind::Roof if self.kind == BirdKind::Pigeon => 1.5,
                    HauntKind::Roof | HauntKind::Wire => 0.6,
                    _ => continue,
                };
            }
            if h.kind.ground() && h.at.y * world::REAL_HEIGHT > f64::from(s.snow) && self.kind != BirdKind::Chough {
                continue;
            }
            let cover: f32 = match h.kind {
                HauntKind::Tree => 1.5,
                HauntKind::Roof => 0.5,
                _ => -0.7,
            };
            score *= (1. + foul * cover).max(0.1);
            let far = h.at.distance(me.at);
            // They would rather go somewhere else than just next door, but not across the valley.
            score *= 1. / (1. + (far as f32 / 130.).powi(2)) * if own == Some(h.id) { 0.3 } else { 1. };
            let off = h.at.distance(s.eye) as f32;
            score *= 1. / (1. + (off / 170.).powi(4));
            for (at, fright) in &self.dread {
                let near = at.distance(h.at) as f32;
                score *= 1. - 0.9 * fright * (1. - near / 45.).max(0.);
            }
            for v in s.vehicles.iter().filter(|v| v.running || v.velocity.length() > 0.5) {
                if h.at.distance_squared(v.at) < f64::from(n.wary * 2.2).powi(2) {
                    score *= 0.25;
                }
            }
            score *= self.luck.between(0.55, 1.);
            if score > best.0 {
                best = (score, Some((*h, feed)));
            }
        }
        best.1
    }

    fn speak(&mut self, s: &Senses, me: &Glimpse, events: &mut Vec<Event>) {
        self.voice -= STEP * if matches!(self.mood, Mood::Chase { .. }) { 4. } else { 1. };
        if self.voice < 0. && !asleep(s.hour, 0.2) {
            self.voice = self.kind.nature().calls * self.luck.between(0.5, 1.6);
            let one = (self.luck.next() * self.birds.len() as f32) as usize;
            events.push(Event { kind: self.kind, at: self.birds.get(one).map_or(me.at, |b| b.at), what: What::Call });
        }
    }

    /// The small things that a bird does while nothing happens.
    fn sit(&mut self, i: usize, asleep: bool, haunts: &Haunts) {
        let n = self.kind.nature();
        let (haunt, feed) = match self.mood {
            Mood::Visit { haunt, feed } => (Some(haunt), feed),
            _ => (None, false),
        };
        let b = &mut self.birds[i];
        // Those whose flock has other plans go after it, one by one.
        b.wait -= STEP;
        if (haunt.is_none() || b.seat.distance_squared(b.at) > 9.) && b.wait < 0. {
            let to = haunt.map_or(Vec3::ZERO, |h| (h.at - b.at).as_vec3());
            b.take_off(to, n, &mut self.luck);
            return;
        }
        (b.velocity, b.spread, b.effort) = (Vec3::ZERO, b.spread * (1. - ease(9.)), 0.);
        b.pitch *= 1. - ease(8.);
        b.bank *= 1. - ease(8.);
        b.yaw += swing(b.yaw, b.facing) * ease(7.);
        let ground = haunt.is_some_and(|h| h.kind.ground());
        let step = b.seat - b.at;
        let far = step.length() as f32;
        if far > 0.004 {
            let pace = if n.hops { n.walk * 1.6 } else { n.walk } * STEP;
            b.at += step * f64::from((pace / far).min(1.));
        }
        b.idle -= STEP;
        let head = if b.idle > 0.25 && feed && ground && far < 0.02 && b.fear < 0.3 { ((b.idle * 6. + b.luck * 9.).sin() * 0.5 + 0.55).clamp(0., 1.) } else { 0. };
        b.peck += (head - b.peck) * ease(14.);
        if b.idle > 0. || far > 0.02 || asleep {
            return;
        }
        let r = self.luck.next();
        if ground {
            b.idle = self.luck.between(0.5, 2.6);
            if r < 0.72 {
                // On to the next bite, staying with the others.
                let home = haunt.map_or(b.at, |h| h.at);
                let stray = ((home - b.at).as_vec3() * 0.12).clamp_length_max(1.);
                b.facing += self.luck.between(-1.1, 1.1);
                let way = (heading(b.facing) + stray).normalize_or_zero();
                b.facing = way.x.atan2(way.z);
                let next = b.at + (way * self.luck.between(0.8, 2.2) * n.room * 1.3).as_dvec3();
                b.seat = DVec3::new(next.x, haunts.ground(next.x, next.z), next.z);
            }
        } else {
            b.idle = self.luck.between(1.5, 8.);
            if r < 0.25 {
                b.facing += PI;
            } else if r < 0.31 && self.left > 3. {
                // One gets up and finds a better place among them.
                b.take_off(Vec3::ZERO, n, &mut self.luck);
                b.wait = 0.3;
                if let Some(h) = haunt {
                    self.seat(i, &h, haunts);
                }
            }
        }
    }

    /// Steers toward its own spot, from above, and brakes with open wings.
    fn land(&mut self, i: usize, haunts: &Haunts, seen: &[(Vec3, Vec3, Stance)], me: &Glimpse) {
        let n = self.kind.nature();
        let b = &mut self.birds[i];
        b.aloft += STEP;
        let to = (b.seat - b.at).as_vec3();
        let level = Vec3::new(to.x, 0., to.z).length();
        let far = to.length();
        let mut aim = to + Vec3::Y * (level * 0.4).min(5.);
        if level > 9. {
            let ahead = b.at + b.velocity.as_dvec3() * 0.5;
            let clear = (haunts.top(ahead.x, ahead.z).min(haunts.top(b.at.x, b.at.z)) - b.at.y) as f32;
            aim.y = aim.y.max(clear.min(4.));
        }
        let pace = (far * 1.25 + 0.7).min(n.pace[1]);
        let mut push = (aim.normalize_or_zero() * pace - b.velocity) * 4.;
        for (k, (p, _, stance)) in seen.iter().enumerate() {
            let off = (b.at - me.at).as_vec3() - *p;
            let d = off.length();
            if k != i && *stance == Stance::Landing && d < n.room * 2. && d > 1e-3 && far > 1.5 {
                push += off / d * 4.;
            }
        }
        b.velocity += limit(push, n.agility * 1.6) * STEP;
        b.at += (b.velocity * STEP).as_dvec3();
        Self::pose(b, n, push, (1. - far / 5.).clamp(0., 1.), &mut self.luck);
        if far < 0.12 + b.velocity.length() * STEP {
            b.at = b.seat;
            b.stance = Stance::Sitting;
            b.velocity = Vec3::ZERO;
            b.idle = self.luck.between(0.4, 2.5);
        } else if b.aloft > 40. {
            // It never got there, so it tries another spot.
            b.stance = Stance::Air;
            b.aloft = 0.;
            if let Some(h) = self.haunt() {
                self.seat(i, &h, haunts);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fly(&mut self, i: usize, s: &Senses, haunts: &Haunts, seen: &[(Vec3, Vec3, Stance)], others: &[Glimpse], me: &Glimpse, prey: Option<&Glimpse>) {
        let n = self.kind.nature();
        let (at, velocity, luck) = (self.birds[i].at, self.birds[i].velocity, self.birds[i].luck);
        let own = (at - me.at).as_vec3();
        let mut pace = n.pace[1] * (0.92 + 0.16 * luck) * (1. + 0.35 * self.alarm);
        // Where to, as a direction on the level, and how high.
        let (way, height) = match self.mood {
            Mood::Visit { haunt, .. } => {
                let b = &mut self.birds[i];
                let top = haunt.top();
                let to = (top - at).as_vec3();
                let level = Vec3::new(to.x, 0., to.z);
                let far = level.length();
                b.wait -= STEP;
                if far < ((at.y - b.seat.y) as f32 * 2.1).clamp(9., 60.) && b.wait < 0. && b.aloft > 1.2 {
                    b.stance = Stance::Landing;
                    b.aloft = 0.;
                }
                let lift = n.lift[0] + (n.lift[1] - n.lift[0]) * (far / 160.).min(1.);
                let way = if far < 14. { Vec3::new(-to.z, 0., to.x) / far.max(1.) + level * 0.03 } else { level / far };
                (way, top.y + f64::from(lift * (far / 45.).min(1.)))
            }
            Mood::Wheel { around, reach, spin } => (circle(at, around, reach * (0.85 + 0.3 * luck), spin), around.y),
            Mood::Soar { around, reach, spin, top } => {
                let reach = reach * (0.65 + 0.7 * luck);
                let near = (at - around).as_vec3();
                let inside = Vec3::new(near.x, 0., near.z).length() < reach * 1.8;
                // Up inside the column, and slowly down between two of them.
                (circle(at, around, reach, spin), if inside { (at.y + 6.).min(top + f64::from(luck * 14.)) } else { at.y - 1. })
            }
            Mood::Chase { .. } => prey.map_or((heading(self.birds[i].yaw), at.y), |p| {
                pace = n.pace[2];
                let lead = p.at + (p.velocity * 0.5).as_dvec3() + DVec3::Y * f64::from(luck - 0.3) * 3.;
                let to = (lead - at).as_vec3();
                // It stoops, passes, and turns for another go.
                (if to.length() < 4. { velocity.normalize_or(Vec3::Z) } else { to.normalize_or(Vec3::Z) }, lead.y)
            }),
        };
        let b = &self.birds[i];
        let mut want = Vec3::new(way.x, 0., way.z).normalize_or(heading(b.yaw)) * pace;
        // Clear of trees, roofs and slopes ahead.
        let soon = at + (velocity * 1.1).as_dvec3();
        let low = haunts.top(soon.x, soon.z).max(haunts.top(at.x, at.z)) + f64::from(n.span) + 1.;
        let arriving = matches!(self.mood, Mood::Visit { haunt, .. } if haunt.top().distance_squared(at) < 30. * 30.);
        let height = if arriving { height } else { height.max(low) };
        let sink = if n.soars { 0.35 } else { 0.8 };
        want.y = ((height - at.y) as f32 * 0.7).clamp(-n.climb * (1. + sink), n.climb);
        if b.aloft < 1.2 {
            want.y = want.y.max(n.climb * 0.9);
        }

        // The seven nearest neighbours: keep off them, fly as they fly, and stay among them.
        let mut push = (want - velocity) * 1.6;
        let mut near = [(f32::MAX, 0usize); NEIGHBOURS];
        for (k, (p, _, stance)) in seen.iter().enumerate() {
            if k == i || *stance != Stance::Air {
                continue;
            }
            let d = p.distance_squared(own);
            if d < near[NEIGHBOURS - 1].0 {
                let mut slot = NEIGHBOURS - 1;
                while slot > 0 && near[slot - 1].0 > d {
                    near[slot] = near[slot - 1];
                    slot -= 1;
                }
                near[slot] = (d, k);
            }
        }
        let tight = 1. - 0.4 * self.alarm;
        let apart = n.apart * tight;
        let (mut off, mut same, mut middle, mut count) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.);
        for (d, k) in near.into_iter().take_while(|v| v.0 < f32::MAX) {
            let (p, v, _) = seen[k];
            let d = d.sqrt().max(0.05);
            if d < apart {
                off += (own - p) / d * (1. - d / apart);
            }
            same += v;
            middle += p;
            count += 1.;
        }
        if count > 0. {
            let [away, along, among] = n.ties;
            push += off * away * n.agility * 0.8 + (same / count - velocity) * along * 1.1 + limit((middle / count - own) / apart, 2.) * among * (1. + self.alarm) * 1.3;
        }
        // Egrets commute in a wedge, each a little behind and beside the next.
        if self.kind == BirdKind::Egret && i > 0 && matches!(self.mood, Mood::Visit { .. }) && !arriving && seen[0].2 == Stance::Air {
            let (p, v, _) = seen[0];
            let ahead = Vec3::new(v.x, 0., v.z).normalize_or(Vec3::Z);
            let rank = i.div_ceil(2) as f32;
            let side = Vec3::new(ahead.z, 0., -ahead.x) * if i % 2 == 1 { 1. } else { -1. };
            let place = p + (side * 1.25 - ahead * 1.15) * rank * n.span * 1.4;
            push = (v + limit((place - own) * 0.9, 5.) - velocity) * 2.4 + off * n.agility * 0.5;
        }

        // Whatever comes too close in the air: cars, kites, crows, and somebody with a flying camera.
        let mut dodge = |from: DVec3, moves: Vec3, reach: f32, hard: f32| {
            let to = (at - from).as_vec3() + (velocity - moves) * 0.35;
            let d = to.length();
            if d < reach {
                push += (to / d.max(0.1) + Vec3::Y * 0.35) * n.agility * hard * (1. - d / reach);
            }
        };
        for v in s.vehicles.iter().filter(|v| v.at.distance_squared(at) < 45. * 45.) {
            dodge(v.at, v.velocity, 7. + v.velocity.length() * 0.3, 2.2);
        }
        if s.drift.length() > 4. {
            dodge(s.eye, s.drift, 9., 1.6);
        }
        for o in others.iter().filter(|o| o.id != self.id && o.at.distance_squared(at) < 60. * 60.) {
            if o.chases == Some(self.id) {
                dodge(o.at, o.velocity, 30., 1.1);
            } else if self.kind.prey() && o.kind == BirdKind::Kite {
                dodge(o.at, o.velocity, 16., 0.8);
            }
        }
        let b = &mut self.birds[i];
        // No two fly quite alike, and gusts throw them about.
        let restless = b.beat * 0.07 + luck * 40.;
        push += Vec3::new(restless.sin(), (restless * 1.3).sin() * 0.5, (restless * 0.83 + 2.).cos()) * n.agility * (0.05 + 0.14 * s.wind);
        let push = limit(push, n.agility * (1. + 0.4 * self.alarm));
        b.velocity += push * STEP;
        let speed = b.velocity.length().max(0.01);
        let least = n.pace[0] * (b.aloft / 1.5).clamp(0.3, 1.);
        b.velocity *= speed.clamp(least, n.pace[2]) / speed;
        b.velocity.y = b.velocity.y.clamp(-n.pace[1] * 0.75, n.climb * 1.35);
        // The wind carries small birds along more than big ones.
        let blown = Vec3::new(0.93, 0., -0.37) * s.wind * 1.6 / (1. + n.span);
        b.at += ((b.velocity + blown) * STEP).as_dvec3();
        let floor = haunts.land().smooth_at(b.at.x, b.at.z) + 0.6;
        if b.at.y < floor {
            b.at.y = floor;
            b.velocity.y = b.velocity.y.max(0.5);
        }
        b.aloft += STEP;
        Self::pose(b, n, push, 0., &mut self.luck);
    }

    /// Turns movement into posture: who climbs beats, who sinks glides, and who turns leans into it.
    fn pose(b: &mut Bird, n: &Nature, push: Vec3, flare: f32, luck: &mut Luck) {
        let speed = b.velocity.length().max(0.1);
        let level = Vec3::new(b.velocity.x, 0., b.velocity.z);
        if level.length() > 0.3 {
            let yaw = level.x.atan2(level.z);
            b.yaw += swing(b.yaw, yaw) * ease(10.);
        }
        let right = Vec3::new(-b.yaw.cos(), 0., b.yaw.sin());
        let lean = (push.dot(right) / 9.8).clamp(-2., 2.).atan();
        b.bank += (lean - b.bank) * ease(5.5);
        let pitch = (b.velocity.y / speed).clamp(-0.9, 0.9).asin() * 0.75 + flare * 0.75;
        b.pitch += (pitch - b.pitch) * ease(7.);
        let hard = 0.35 + b.velocity.y / n.climb * 0.75 + push.dot(b.velocity) / speed / n.agility * 0.5 + (n.pace[1] * 0.75 - speed).max(0.) * 0.12;
        let mut effort = if b.aloft < 1.2 || flare > 0. { 1. } else { hard.clamp(0., 1.) };
        let mut spread: f32 = 1.;
        if n.soars && n.span > 1. && b.aloft > 2. {
            // A few beats now and then, and otherwise none.
            effort = if hard > 1.05 || (b.idle < 0.9 && hard > 0.2) { effort.max(0.6) } else { 0. };
        } else if n.span < 0.3 && b.aloft > 1. && flare <= 0. {
            // Small birds bound: a burst of beats, then closed wings.
            let part = (b.idle * 1.7).fract();
            if part < 0.35 && b.velocity.y < n.climb * 0.5 {
                (effort, spread) = (0., 0.12);
            } else {
                effort = 1.;
            }
        } else if effort < 0.45 && b.idle < 1.6 {
            effort = 0.;
        } else {
            effort = effort.max(0.45);
        }
        b.idle -= STEP;
        if b.idle < 0. {
            b.idle = luck.between(2., 6.);
        }
        // Fast dives are flown with half-closed wings.
        if b.velocity.y < -n.pace[1] * 0.4 {
            spread = spread.min(0.55);
        }
        b.effort += (effort - b.effort) * ease(12.);
        b.spread += (spread - b.spread) * ease(14.);
        b.beat += n.beat * TAU * (0.75 + 0.25 * b.effort) * (0.94 + 0.12 * b.luck) * STEP * if b.effort > 0.04 { 1. } else { 0.02 };
        b.peck = 0.;
    }
}

/// The way along a circle, and back to it from inside and outside.
fn circle(at: DVec3, around: DVec3, reach: f32, spin: f32) -> Vec3 {
    let out = (at - around).as_vec3();
    let out = Vec3::new(out.x, 0., out.z);
    let far = out.length().max(0.1);
    let out = out / far;
    let round = Vec3::new(out.z, 0., -out.x) * spin;
    (round + out * ((reach - far) / reach * 1.6).clamp(-3., 1.)).normalize_or(round)
}
