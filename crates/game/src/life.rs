//! Everything that happens by itself: animals and people on foot, rocks that come down, showers, and birds. The simulation
//! decides what they do. This carries what they have to know to them, and what they did to the picture and the ears.
use crate::drive::Drive;
use glam::{DVec3, Quat, Vec3};
use render::air::{AirLayer, Puff};
use render::birds::{Bird, BirdLayer};
use render::people::{Doing, Moves, Part, PeopleLayer, Person, Trade};
use render::life::{stone, LifeLayer, Rock, Scree, Walker};
use render::{sun_at, Lamp};
use sim::birds::{Birds, Noise, Senses, Shown, Vehicle};
use sim::{forecast, Gaze, Happening, HappeningKind, Happenings, HeldWeather, Hospitality, JourneyWeather, RoadFeel, RoadTraffic, Rockfall, SimWorld, Wayfarers, ROCKS, ROCK_SIZES};
use std::sync::Arc;
use world::{dryness_at, smoothstep, Land, REAL_HEIGHT};

/// Metres in one second that sound travels.
pub const SOUND: f32 = 343.;
/// Seconds that a truck has to stand silent before a bird trusts its roof, and the solar panel on it, above and behind its middle.
const TRUSTED: f32 = 10.;
/// How much faster than the journey's own clock showers come and go, so that one comes about every twenty minutes.
const HASTE: f64 = 4.;
const ROOF: [Vec3; 2] = [Vec3::new(0.25, 1.56, -0.03), Vec3::new(-0.25, 1.56, -0.62)];

/// Those on foot and the hills above the road, in the same steps as the truck.
pub struct Wayside {
    pub wayfarers: Wayfarers,
    pub rockfall: Rockfall,
    /// The places beside the road, and everybody there.
    pub hospitality: Hospitality,
    happenings: Happenings,
    /// What could be heard since somebody last cleared it, in the world.
    pub heard: Vec<Happening>,
}

impl Wayside {
    pub fn new(land: Arc<Land>, flow: &mut RoadTraffic, sim: &mut SimWorld, seed: i32, hour: f64, at: DVec3, weather: &JourneyWeather) -> Self {
        let rockfall = Rockfall::new(land.clone(), sim, seed);
        let mut hospitality = Hospitality::new(land.clone(), flow, seed);
        hospitality.settle(sim, flow, hour, weather.now.rain, weather.now.snow);
        let mut wayfarers = Wayfarers::new(land, flow, sim, seed);
        wayfarers.settle(sim, at.x, at.z, hour);
        Self { wayfarers, rockfall, hospitality, happenings: Happenings::new(), heard: vec![] }
    }

    pub fn rebase(&mut self, sim: &mut SimWorld, dx: f64, dz: f64) {
        self.wayfarers.rebase(sim, dx, dz);
        self.rockfall.rebase(sim, dx, dz);
    }

    /// Before physics moves anything.
    pub fn step(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic, weather: &JourneyWeather, hour: f64, horn: bool) {
        self.wayfarers.step(sim, flow, &mut self.happenings, hour, horn);
        self.hospitality.step(sim, flow, hour, weather.now.rain, weather.now.snow);
        let (p, v) = (sim.trucks[0].position(&sim.physics), sim.trucks[0].linvel(&sim.physics));
        self.rockfall.step(sim, flow, weather, &mut self.happenings, p, v);
    }

    pub fn after_step(&mut self, sim: &mut SimWorld) {
        self.rockfall.after_step(sim, &mut self.happenings);
        let (ox, oz) = sim.origin;
        self.heard.extend(self.happenings.take().map(|h| Happening { x: h.x + ox, z: h.z + oz, ..h }));
        if self.heard.len() > 96 {
            self.heard.drain(..48);
        }
    }

    /// Has the hill come down ahead of the truck, if it is steep enough there.
    pub fn slide(&mut self, sim: &mut SimWorld, flow: &mut RoadTraffic) -> bool {
        let (p, v) = (sim.trucks[0].position(&sim.physics), sim.trucks[0].linvel(&sim.physics));
        // A truck that stands looks at where its nose points.
        let q = sim.trucks[0].rotation(&sim.physics);
        let nose = world::Vec3::new(2. * (q.x * q.z + q.w * q.y), 0., 1. - 2. * (q.x * q.x + q.y * q.y));
        self.rockfall.begin(sim, flow, &mut self.happenings, p, if v.x.hypot(v.z) > 1. { v } else { nose })
    }
}

/// The shapes of the rocks, the same that physics rolls.
pub fn rock_shapes() -> Vec<render::life::Mesh> {
    (0..ROCKS).map(|k| stone(if ROCK_SIZES[k] > 0.25 { 2 } else { 1 }, |[x, y, z]| (sim::rock_reach(k, x.into(), y.into(), z.into()) * ROCK_SIZES[k]) as f32)).collect()
}

/// What the sky should be doing, before showers have their say.
#[derive(Clone, Copy)]
pub struct Wish {
    pub rain: f32,
    pub clouds: f32,
    pub wind: f32,
    /// Real metres above which it snows instead.
    pub snow: f32,
}

/// Showers that pass by themselves, on top of whatever the player asks for.
#[derive(Default)]
pub struct Showers {
    /// Whether they come at all.
    pub pass: bool,
    fall: Option<f32>,
    /// Seconds for which the player's own choice of weather is left alone.
    quiet: f32,
    /// Whether one is falling now.
    pub here: bool,
}

/// How long the weather stays as the player chose it before a shower may pass again, in seconds.
const QUIET: f32 = 600.;

impl Showers {
    /// Ends the shower that is passing, for the player has just said what the weather should be.
    pub fn wave_off(&mut self) {
        self.quiet = QUIET;
    }

    /// Lets the weather over a place go on by `dt` seconds. `weather` keeps what it has done to the roads.
    pub fn blow(&mut self, weather: &mut JourneyWeather, wish: Wish, eye: DVec3, dt: f32) {
        if self.pass {
            weather.hours += f64::from(dt) * sim::PACE * (HASTE - 1.) / 3600.;
        }
        let coming = forecast(weather.seed, eye.x, eye.y, eye.z, weather.hours);
        // One that was sent away does not come back halfway through.
        self.quiet = (self.quiet - dt).max(if self.quiet > 0. && coming.rain + coming.snow > 0.02 { 1. } else { 0. });
        let natural = self.pass && self.quiet <= 0.;
        let w = if natural { coming } else { sim::Weather { cloud: 0., haze: 0., wind: 0., ..sim::fair_weather() } };
        self.here = w.rain + w.snow > 0.02;
        let fall = ((w.rain + w.snow) as f32).max(wish.rain);
        // It starts and ends over a few seconds.
        let now = self.fall.map_or(fall, |f| f + (fall - f) * (1. - (-dt / if self.quiet > 0. { 1.2 } else { 2.5 }).exp()));
        self.fall = Some(now);
        let fall = if now < 0.004 { 0. } else { f64::from(now) };
        let line = f64::from(wish.snow);
        let cold = smoothstep(line - 260., line + 90., eye.y * REAL_HEIGHT);
        let rain = fall * (1. - cold);
        weather.held = Some(HeldWeather {
            cloud: Some(w.cloud.max(wish.clouds.into()).max(0.92 * smoothstep(0., 0.45, fall))),
            rain: Some(rain),
            snow: Some(fall * cold),
            haze: Some(w.haze),
            fog: Some(w.fog * 0.8),
            dust: Some(w.dust),
            wind: Some(w.wind.max(wish.wind.into()).max(0.25 * fall + f64::from(wish.wind))).map(|v| v.min(1.)),
            thunder: Some(if natural { w.thunder.max(rain * smoothstep(0.6, 0.95, rain)) } else { rain * smoothstep(0.6, 0.95, rain) }),
            warmth: Some(if cold > 0.5 { -1. } else { 14. }),
            deck: None,
            veil: Some(0.45 * smoothstep(0.1, 0.8, rain)),
        });
        weather.advance(dt.into(), eye.x, eye.y, eye.z);
        if self.quiet > 0. && fall == 0. {
            // Whoever asks for a dry day does not want to wait for the road.
            weather.wet *= (-f64::from(dt) / 25.).exp();
        }
    }
}

/// What tyres feel of the weather, or nothing on a dry day.
pub fn feel(weather: &JourneyWeather, wet: f32, snow: f32) -> Option<RoadFeel> {
    let wet = weather.wet.max(wet.into());
    (wet > 0.02 || weather.fresh > 0.02).then(|| RoadFeel { wet, fresh: weather.fresh, freeze: snow.into(), melt: 0., ice: 0., sheltered: weather.sheltered })
}

/// Hands walkers, rocks and stones to the picture, between the last two steps.
pub fn show(drive: &Drive, layer: &mut LifeLayer, air: &mut AirLayer, knocks: &mut [u32; ROCKS], dt: f32) {
    layer.walkers.clear();
    layer.rocks.clear();
    let (Some(side), true) = (&drive.wayside, drive.flow.is_some()) else {
        layer.rubble.follow(None, 0., air, |_, _| 0., dt);
        return;
    };
    let t = drive.between();
    let wet = drive.weather.wet as f32;
    layer.walkers.extend(side.wayfarers.walkers.iter().map(|w| {
        // More than this in one step means that somebody was put there.
        let leap = (w.at.x - w.was.x).abs() + (w.at.z - w.was.z).abs() > 2.5;
        let (a, b) = (drive.to_world(w.was), drive.to_world(w.at));
        Walker { here: w.here, kind: w.kind as usize, at: if leap { b } else { a.lerp(b, t) }, yaw: w.yaw as f32, look: w.look as f32, size: w.size as f32, slope: w.slope as f32, graze: w.graze as f32, pace: w.pace as f32, jumps: w.jumps }
    }));
    let place = |p: &[f32]| drive.to_world(world::Vec3::new(p[0].into(), p[1].into(), p[2].into()));
    for (k, r) in side.rockfall.rocks.iter().enumerate() {
        if !r.here {
            knocks[k] = r.knocks;
            continue;
        }
        let p = &r.pose;
        let at = place(&p[7..]).lerp(place(p), t);
        let turn = Quat::from_slice(&p[10..14]).slerp(Quat::from_slice(&p[3..7]), t as f32).normalize();
        layer.rocks.push(Rock { shape: k, at, turn });
        let v = Vec3::new(r.v.x as f32, 0., r.v.z as f32);
        let (size, blow) = (r.size as f32, r.blow as f32);
        if knocks[k] != r.knocks {
            knocks[k] = r.knocks;
            for _ in 0..1 + (blow * 5.) as i32 {
                layer.rubble.puff(air, at - DVec3::Y * r.size * 0.6, v * 0.25, 0.8 + size * 2.8, 0.4 + blow * 0.5, wet);
            }
        }
    }
    let scree = side.rockfall.slide.map(|s| Scree { at: drive.to_world(world::Vec3::new(s.x, s.y, s.z)), down: Vec3::new(s.dx as f32, 0., s.dz as f32), age: s.age as f32, strength: s.strength as f32 });
    if let Some(s) = &scree {
        layer.dry = dryness_at(s.at.x, s.at.z) as f32;
    }
    let land = &drive.land;
    layer.rubble.follow(scree, wet, air, |x, z| land.height_at(x, z, &[]), dt);
}

/// People at the places beside the road, and the lamps and the smoke over them.
#[derive(Default)]
pub struct Hearths {
    pub shown: bool,
    due: f32,
    puffs: u32,
}

impl Hearths {
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, drive: &Drive, layer: &mut PeopleLayer, hoses: &mut Vec<(DVec3,DVec3,f32)>, lamps: &mut Vec<Lamp>, air: &mut AirLayer, eye: DVec3, hour: f32, dt: f32) {
        layer.people.clear();
        hoses.clear();
        lamps.clear();
        let (Some(side), true) = (&drive.wayside, self.shown && drive.flow.is_some()) else { return };
        let host = &side.hospitality;
        let t = drive.between();
        let v3 = |p: world::Vec3| DVec3::new(p.x, p.y, p.z);
        // Hands go up against the sun, so only while it shines, and not in a kitchen.
        let sunny = sun_at(hour).y > 0.1;
        layer.people.extend(host.people.iter().map(|p| Person {
            here: p.here,
            at: v3(p.was).lerp(v3(p.at), t),
            yaw: p.yaw as f32,
            trade: trade(p.role),
            woman: p.woman,
            size: p.size as f32,
            holds: p.holds.map(part),
            moves: Moves { doing: if p.doing == sim::Activity::LookAround && !(sunny && p.role > sim::Role::Waiter) { Doing::Wait } else { doing(p.doing) }, luck: p.luck as f32, seated: p.seated as f32, seat: p.seat as f32, table: p.table, pace: p.pace as f32, gaze: p.gaze as f32, ..Moves::default() },
            jumps: p.jumps,
        }));
        // Somebody lights the lamps while there is still a little light.
        let dusk = ((0.16 - sun_at(hour).y) / 0.2).clamp(0., 1.);
        self.due += dt * 9.;
        let puffs = self.due as u32;
        self.due -= puffs as f32;
        let wind = drive.weather.now.wind as f32;
        for (id, a) in drive.land.stations.iter().enumerate() {
            if (eye.x-a.x).abs().max((eye.z-a.z).abs()) > 180. { continue }
            let flow = drive.flow.as_ref().unwrap();
            for lane in 0..a.lanes {
                let d = a.lane(lane);
                if dusk > 0.02 {
                    lamps.push(Lamp { at: v3(a.at(0.,d)) + DVec3::Y*4.2, colour: Vec3::new(0.86,0.93,1.) * dusk * 1.9, reach: 8., toward: Vec3::ZERO, edge: 0. });
                }
                let sale = flow.fuel.sale.filter(|s| (s.station,s.lane)==(id,lane) && !s.done);
                let visit = flow.vehicles.iter().filter_map(|v|Some((v, v.service?)))
                    .find(|(_, s)| (s.id,s.lane)==(id,lane) && !s.depart && s.elapsed>0.);
                let elapsed = sale.map(|s|s.elapsed).or_else(||visit.map(|(_,s)|s.elapsed)).unwrap_or(0.);
                if sale.is_some_and(|s| s.filled > 0.) || visit.is_some_and(|(_,s)| s.connected()) {
                    let tanker = visit.is_some_and(|(_,s)|s.order.is_some());
                    let source = v3(a.at(-0.45, d+1.77)) + DVec3::Y * if tanker {0.61} else {1.65};
                    let end = if let Some((v,s)) = visit {
                        v3(a.at(s.side*(1.-v.kind.length*0.29),d+v.kind.width*0.47))
                    } else {
                        let at = drive.at();
                        let (u,depth) = a.local(at.x,at.z);
                        let side = if depth > d+0.7 {0.35} else {0.86};
                        v3(a.at(u-1.,depth+side))
                    };
                    hoses.push((source, end+DVec3::Y*0.91, if tanker {0.098} else {0.041}));
                }
                let walk = (elapsed/1.6).min(1.);
                layer.people.push(Person {
                    here: true, at: v3(a.at(-1.68 + walk*0.78, d+2.-walk*0.39)) + DVec3::Y * 0.19,
                    yaw: (-a.hz).atan2(a.hx) as f32, trade: Trade::Attendant, woman: (id+lane)%4==0, size: 0.99, holds: None,
                    moves: Moves { doing: if walk==0. {Doing::Wait} else if walk<1. {Doing::Walk} else {Doing::Work},
                        luck: ((id+lane) as f32 * 0.618).fract(), pace: walk as f32 * 2., ..Moves::default() },
                    jumps: (id*4+lane) as u32,
                });
            }
        }
        for h in host.houses.iter().filter(|h| h.awake) {
            let far = eye.distance(DVec3::new(h.e.x, h.e.y, h.e.z)) as f32;
            let place = |[u, up, v]: [f64; 3]| v3(h.e.world(u, up, v));
            let open = h.e.is_open(hour.into());
            if open && dusk > 0.02 && far < 190. {
                let share = dusk * ((190. - far) / 50.).min(1.);
                lamps.extend(h.e.lamps.iter().map(|&l| Lamp { at: place(l), colour: Vec3::new(1., 0.62, 0.3) * 1.15 * share, reach: 8.5, toward: Vec3::ZERO, edge: 0. }));
            }
            if !open || far > 150. {
                continue;
            }
            for _ in 0..puffs {
                self.puffs = self.puffs.wrapping_add(1);
                let luck = |k: u32| ((self.puffs * 7 + k) as f32 * 0.618).fract() - 0.5;
                let drift = Vec3::new(0.25 + 0.9 * wind, 0., 0.12) + Vec3::new(luck(1), 0., luck(2)) * 0.2;
                // Every third puff is steam off the kettle, and the rest is smoke from the pipe.
                air.emit(if self.puffs % 3 == 0 {
                    Puff { at: place(h.e.kettle) + DVec3::Y * 0.1, velocity: drift * 0.2 + Vec3::Y * 0.42, life: 1.7 + luck(3), size: 0.2, gravity: -0.05, opacity: 0.3, colour: Vec3::splat(0.92) }
                } else {
                    Puff { at: place(h.e.chimney) + DVec3::Y * 0.12, velocity: drift + Vec3::Y * 0.75, life: 6. + 3. * luck(3), size: 0.85 + 0.4 * luck(4), gravity: -0.02, opacity: 0.2, colour: Vec3::new(0.62, 0.64, 0.68) }
                });
            }
        }
    }
}

fn trade(role: sim::Role) -> Trade {
    match role {
        sim::Role::Cook => Trade::Cook,
        sim::Role::Waiter => Trade::Waiter,
        sim::Role::Driver => Trade::Driver,
        sim::Role::Tourist => Trade::Tourist,
        sim::Role::Local => Trade::Local,
        sim::Role::Child => Trade::Child,
    }
}

fn part(held: sim::Held) -> Part {
    match held {
        sim::Held::Glass => Part::Glass,
        sim::Held::Plate => Part::Plate,
        sim::Held::Kettle => Part::Kettle,
        sim::Held::Ladle => Part::Ladle,
        sim::Held::Phone => Part::Phone,
    }
}

fn doing(a: sim::Activity) -> Doing {
    use sim::Activity::*;
    match a {
        WalkTo => Doing::Walk,
        Stand => Doing::Stand,
        Eat => Doing::Eat,
        Drink => Doing::Drink,
        Talk => Doing::Talk,
        Work => Doing::Work,
        Serve => Doing::Serve,
        LookAround => Doing::LookAround,
        Wait => Doing::Wait,
        Ride => Doing::Ride,
    }
}

/// What whoever watches the birds knows about them, and what they know about the world.
pub struct Flocks {
    pub birds: Birds,
    pub shown: bool,
    figures: Vec<Shown>,
    vehicles: Vec<Vehicle>,
    noises: Vec<Noise>,
    honks: Vec<u32>,
    horn: bool,
    running: bool,
    silent: f32,
    eye: Option<DVec3>,
}

/// Everything else that a bird can notice in one picture.
pub struct Around<'a> {
    pub eye: DVec3,
    pub gaze: Option<Gaze>,
    pub flying: bool,
    pub cars: &'a [render::traffic::Car],
    pub hour: f32,
    pub snow: f32,
    pub thunder: bool,
    pub dt: f32,
}

impl Flocks {
    pub fn new(land: Arc<Land>) -> Self {
        Self { birds: Birds::new(land, 17), shown: true, figures: vec![], vehicles: vec![], noises: vec![], honks: vec![], horn: false, running: true, silent: 0., eye: None }
    }

    /// Lets the birds see and hear what goes on, and live on for `dt` seconds. `ready` has a new place lived in at once.
    pub fn follow(&mut self, drive: &Drive, a: &Around, ready: bool) {
        self.birds.events.clear();
        if !self.shown {
            return;
        }
        let (at, turn, _) = drive.shown();
        let running = drive.cabin.running();
        self.vehicles.clear();
        self.noises.clear();
        self.vehicles.push(Vehicle { at, velocity: drive.velocity(), running });
        self.vehicles.extend(a.cars.iter().filter(|c| c.here).map(|c| Vehicle { at: c.at, velocity: c.turn * Vec3::Z * c.speed, running: true }));
        if drive.horn && !self.horn {
            self.noises.push(Noise { at, loud: 1. });
        }
        if running && !self.running {
            self.noises.push(Noise { at, loud: 0.3 });
        }
        (self.horn, self.running) = (drive.horn, running);
        if let Some(flow) = &drive.flow {
            self.honks.resize(flow.vehicles.len(), 0);
            for ((heard, v), car) in self.honks.iter_mut().zip(&flow.vehicles).zip(a.cars) {
                if *heard != v.honks && v.here && v.honks > 0 {
                    self.noises.push(Noise { at: car.at, loud: 0.7 });
                }
                *heard = v.honks;
            }
        }
        if let Some(side) = &drive.wayside {
            // A hill that comes down is worse than any horn.
            self.noises.extend(side.heard.iter().filter_map(|h| match h.kind {
                HappeningKind::Rockfall => Some(Noise { at: DVec3::new(h.x, h.y, h.z), loud: 1.3 }),
                HappeningKind::Rock if h.strength > 0.4 => Some(Noise { at: DVec3::new(h.x, h.y, h.z), loud: 0.5 }),
                HappeningKind::Dog => Some(Noise { at: DVec3::new(h.x, h.y, h.z), loud: 0.25 }),
                _ => None,
            }));
        }
        if a.thunder {
            self.noises.push(Noise { at: a.eye + DVec3::Y * 20., loud: 1. });
        }
        self.silent = if running || drive.speed().abs() > 0.2 { 0. } else { self.silent + a.dt };
        let perch = (self.silent > TRUSTED).then(|| (at + (turn * ROOF[0]).as_dvec3(), at + (turn * ROOF[1]).as_dvec3()));
        let drift = match self.eye {
            Some(e) if a.flying && a.dt > 0. && e.distance(a.eye) < 60. => (a.eye - e).as_vec3() / a.dt,
            _ => Vec3::ZERO,
        };
        self.eye = Some(a.eye);
        let w = &drive.weather;
        let senses = Senses { eye: a.eye, gaze: a.gaze, drift, hour: a.hour, wind: w.now.wind as f32, clouds: w.now.cloud as f32, wet: (w.now.rain + w.now.snow) as f32, snow: a.snow, vehicles: &self.vehicles, noises: &self.noises, perch };
        if ready {
            self.birds.settle(&senses);
        } else {
            self.birds.update(&senses, a.dt);
        }
    }

    /// Hands them to the picture.
    pub fn show(&mut self, layer: &mut BirdLayer) {
        layer.birds.clear();
        if self.shown {
            self.birds.show(&mut self.figures);
            layer.birds.extend(self.figures.iter().map(figure));
        }
    }

    /// The middle of the flock that is nearest to a place, and how many it has.
    pub fn nearest(&self, eye: DVec3) -> Option<(DVec3, usize)> {
        self.birds.flocks.iter().filter(|f| !f.kind.raptor() && f.birds.len() > 3).map(|f| (f.middle(), f.birds.len())).min_by(|a, b| a.0.distance_squared(eye).total_cmp(&b.0.distance_squared(eye)))
    }
}

/// A bird as the picture wants it. The looks are in the order of the kinds.
pub fn figure(s: &Shown) -> Bird {
    Bird { look: s.kind as usize, at: s.at, turn: s.turn, beat: s.beat, effort: s.effort, spread: s.spread, peck: s.peck, stands: s.stands, flare: s.flare, there: s.there, luck: s.luck }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::birds::{looks, MOST};

    /// Both lists are written by hand, on two sides that know nothing of each other.
    #[test]
    fn birds_look_like_what_they_are() {
        assert_eq!(looks().len(), sim::birds::BIRD_KINDS);
        for (kind, look) in sim::birds::BirdKind::ALL.into_iter().zip(looks()) {
            assert_eq!(kind.nature().span, look.span, "{kind:?}");
        }
        const { assert!(sim::birds::MOST_BIRDS <= MOST) };
    }

    #[test]
    fn showers_come_and_go_over_the_valley() {
        // Hours of weather between Kullu and Manali, a minute of play for each fifth of an hour.
        let (mut wet, mut spells, mut was) = (0, 0, false);
        for k in 0..2400 {
            let w = forecast(100, 4200., 380., -11000., 10. + f64::from(k) * 0.1);
            let rains = w.rain + w.snow > 0.05;
            wet += i32::from(rains);
            spells += i32::from(rains && !was);
            was = rains;
        }
        println!("it rains {:.0} % of the time, in {spells} spells over {:.0} minutes of play", f64::from(wet) / 24., 240. * 60. / sim::PACE / HASTE);
        assert!((60..1000).contains(&wet) && spells > 5);
    }

    #[test]
    fn a_drive_that_starts_with_the_showers_waved_off_starts_dry() {
        let at = DVec3::new(4200., 380., -11000.);
        let wish = Wish { rain: 0., clouds: 0.38, wind: 0.3, snow: 3900. };
        let mut rainy = 0;
        // Whatever hour the clock has given the weather.
        for hour in 0..240 {
            let begin = 12. + f64::from(hour);
            let coming = sim::forecast(100, at.x, at.y, at.z, begin);
            rainy += i32::from(coming.rain + coming.snow > 0.02);
            let mut w = JourneyWeather::new(100, begin);
            let mut showers = Showers { pass: true, ..Showers::default() };
            showers.wave_off();
            for second in 0..590 {
                showers.blow(&mut w, wish, at, 1.);
                assert!(w.now.rain == 0. && w.now.snow == 0. && w.wet == 0. && !showers.here, "wet after {second} s from hour {begin}");
            }
        }
        assert!(rainy > 10, "only {rainy} of the starts would have been wet");
    }

    #[test]
    fn a_shower_stops_when_the_player_says_so_and_another_comes_later() {
        let at = DVec3::new(4200., 380., -11000.);
        let wish = Wish { rain: 0., clouds: 0.2, wind: 0.2, snow: 3900. };
        let mut w = JourneyWeather::new(100, 10.);
        let mut showers = Showers { pass: true, ..Showers::default() };
        let seconds = |showers: &mut Showers, w: &mut JourneyWeather, most: u32, until: &dyn Fn(&JourneyWeather) -> bool| (0..most * 10).find(|_| {
            showers.blow(w, wish, at, 0.1);
            until(w)
        }).map(|k| k / 10);
        assert!(seconds(&mut showers, &mut w, 7200, &|w| w.now.rain > 0.3 && w.wet > 0.8).is_some() && showers.here);
        showers.wave_off();
        let dry = seconds(&mut showers, &mut w, 60, &|w| w.now.rain == 0.);
        assert!(dry.is_some_and(|s| s < 10), "{dry:?}");
        assert!(seconds(&mut showers, &mut w, 120, &|w| w.wet < 0.03).is_some(), "{}", w.wet);
        assert_eq!(seconds(&mut showers, &mut w, 420, &|w| w.now.rain > 0.), None);
        assert!(seconds(&mut showers, &mut w, 7200, &|w| w.now.rain > 0.1).is_some());
    }

    #[test]
    fn it_rains_below_the_snow_line_and_snows_above() {
        let mut showers = Showers::default();
        let wish = Wish { rain: 0.8, clouds: 0.2, wind: 0.2, snow: 3000. };
        let fallen = [900., 4000.].map(|real| {
            let mut w = JourneyWeather::new(1, 10.);
            showers.fall = None;
            showers.blow(&mut w, wish, DVec3::new(0., real / REAL_HEIGHT, 0.), 0.1);
            (w.now.rain, w.now.snow, w.wet, w.fresh, w.now.cloud)
        });
        assert!(fallen[0].0 > 0.7 && fallen[0].1 == 0. && fallen[0].2 > 0.9 && fallen[0].4 > 0.8, "{fallen:?}");
        assert!(fallen[1].1 > 0.7 && fallen[1].0 == 0. && fallen[1].3 > 0.9, "{fallen:?}");
        // Once it stops, the road stays wet for a while and dries in the end.
        let mut w = JourneyWeather::new(1, 12.);
        showers.fall = None;
        showers.blow(&mut w, wish, DVec3::ZERO, 0.1);
        for _ in 0..200 {
            showers.blow(&mut w, Wish { rain: 0., ..wish }, DVec3::ZERO, 0.1);
        }
        assert!(w.now.rain == 0. && w.wet > 0.6 && feel(&w, 0., 3000.).is_some(), "{} {}", w.now.rain, w.wet);
        for _ in 0..9000 {
            showers.blow(&mut w, Wish { rain: 0., ..wish }, DVec3::ZERO, 0.1);
        }
        assert!(feel(&w, 0., 3000.).is_none(), "{}", w.wet);
    }
}
