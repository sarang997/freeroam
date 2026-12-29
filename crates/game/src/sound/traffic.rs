//! Everyone else on the road: engines that change gear, tyres, air brakes, horns and crashes.
use super::{clamp01, damp, shelter, Scene};
use audio::bank::{EngineName, Name};
use audio::cabin::ALONGSIDE;
use audio::mixer::{Bus, Desk, Held, Hit, Spot, Wave};
use glam::Vec3;
use render::traffic::Car;
use sim::VehicleName;
use world::{RoadKind, RoadNet, ROAD_STEP};

struct Kind {
    engine: EngineName,
    /// Lowest and highest engine speed, and the road speed in m/s at which each gear reaches the highest.
    idle: f32,
    top: f32,
    gears: [f32; 5],
    loud: f32,
    pitch: f32,
    /// Metres within which it is at its loudest.
    near: f32,
    tyres: f32,
    horn: Name,
    /// Loudness of its turbo, of its loose bodywork on bad roads, and of the air that it pushes aside.
    turbo: f32,
    body: f32,
    bulk: f32,
}

/// In the order of `VehicleName`: bus, lorry, jeep, car, pickup, bike.
const KINDS: [Kind; 6] = [
    Kind { engine: EngineName::Lorry, idle: 560., top: 2050., gears: [2.9, 5.4, 8.8, 13.5, 20.], loud: 0.95, pitch: 0.92, near: 7., tyres: 0.34, horn: Name::HornBus, turbo: 0.02, body: 0.3, bulk: 1. },
    Kind { engine: EngineName::Lorry, idle: 580., top: 2200., gears: [2.3, 4.4, 7.4, 11.6, 18.], loud: 1., pitch: 1., near: 7., tyres: 0.34, horn: Name::HornLorry, turbo: 0.026, body: 0.42, bulk: 1. },
    Kind { engine: EngineName::Jeep, idle: 780., top: 3200., gears: [4.4, 8., 12.6, 19., 27.], loud: 0.62, pitch: 1., near: 5., tyres: 0.24, horn: Name::HornCar, turbo: 0.008, body: 0.16, bulk: 0.55 },
    Kind { engine: EngineName::Car, idle: 860., top: 4000., gears: [5.6, 10.4, 16., 23., 31.], loud: 0.36, pitch: 1., near: 5., tyres: 0.24, horn: Name::HornCar, turbo: 0., body: 0.05, bulk: 0.45 },
    Kind { engine: EngineName::Jeep, idle: 760., top: 3000., gears: [4.4, 8.2, 13., 19.5, 28.], loud: 0.66, pitch: 0.93, near: 5., tyres: 0.25, horn: Name::HornCar, turbo: 0.009, body: 0.22, bulk: 0.6 },
    Kind { engine: EngineName::Bike, idle: 980., top: 3700., gears: [5., 9., 13.6, 19., 26.], loud: 0.6, pitch: 1., near: 4.5, tyres: 0.08, horn: Name::HornBike, turbo: 0., body: 0., bulk: 0.18 },
];

/// Vehicles heard at once. The nearest ones win.
const VOICES: usize = 5;
const REACH: f32 = 150.;
const CRASH_REACH: f32 = 420.;
const HORN_REACH: f64 = 215.;

struct Voice {
    spot: Spot,
    engine: Option<Held>,
    tyres: Option<Held>,
    /// Tyres on loose ground, bodywork and turbo.
    stones: Option<Held>,
    body: Option<Held>,
    turbo: Option<Held>,
    hidden: f32,
    /// How loose the road is under it, and seconds until somebody looks again.
    loose: f32,
    look: f32,
}

impl Voice {
    fn stop(self, desk: &mut Desk) {
        for held in [self.engine, self.tyres, self.stones, self.body, self.turbo].into_iter().flatten() {
            desk.stop(held, 0.4);
        }
        desk.leave(self.spot, 1.8);
    }
}

/// What is remembered about each vehicle, heard or not.
struct Driver {
    gear: usize,
    rpm: f32,
    load: f32,
    boost: f32,
    shifted: f64,
    /// When it last went past the listener.
    passed: f64,
    moving: bool,
    struck: bool,
    groaned: bool,
    honks: u32,
    jumps: Option<u32>,
    voice: Option<Voice>,
}

impl Driver {
    const NEW: Self = Self { gear: 0, rpm: 700., load: 0.3, boost: 0., shifted: 0., passed: 0., moving: false, struck: false, groaned: false, honks: 0, jumps: None, voice: None };
}

#[derive(Default)]
pub struct Traffic {
    drivers: Vec<Driver>,
    sorted: f32,
    turn: usize,
    order: Vec<(f32, f32, usize)>,
}

impl Traffic {
    /// Vehicles that have been heard to go past, for tests.
    #[cfg(test)]
    pub fn passes(&self) -> usize {
        self.drivers.iter().filter(|d| d.passed > 0.).count()
    }

    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) {
        let (land, cars, dt, now) = (&scene.drive.land, scene.cars, scene.dt, desk.now());
        let net = RoadNet::new(land);
        let drift = if scene.flying { Vec3::ZERO } else { scene.drive.velocity() };
        self.drivers.resize_with(self.drivers.len().max(cars.len()), || Driver::NEW);
        self.sorted -= dt;
        self.turn += 1;
        // Somebody new in the same seat is another vehicle, somewhere else.
        for (d, car) in self.drivers.iter_mut().zip(cars) {
            if car.silent {
                // The driver has turned the key.
                if let Some(voice) = d.voice.take() {
                    voice.stop(desk);
                }
            }
            if d.jumps != Some(car.jumps) || !car.here {
                if let Some(voice) = d.voice.take() {
                    voice.stop(desk);
                    self.sorted = 0.;
                }
                let gear = KINDS[car.name].gears.iter().position(|top| car.speed.abs() < top * 0.8).unwrap_or(4);
                *d = Driver { jumps: Some(car.jumps), gear, struck: car.struck, honks: u32::MAX, ..Driver::NEW };
            }
        }
        if self.sorted <= 0. {
            self.sorted = 0.25;
            self.assign(desk, scene);
        }
        for (i, car) in cars.iter().enumerate().filter(|(_, c)| c.here) {
            let (d, kind) = (&mut self.drivers[i], &KINDS[car.name]);
            let velocity = car.turn * Vec3::Z * car.speed;
            let changed = shift(d, car, kind, velocity, now, dt);
            if let Some(voice) = &mut d.voice {
                // Looking for hills in the way takes a few looks at the land, so the vehicles take turns.
                if i % 4 == self.turn % 4 {
                    voice.hidden += (shelter(land, scene.eye, car.at) - voice.hidden) * 0.3;
                }
                desk.shift(&voice.spot, car.at, voice.hidden);
                voice.look -= dt;
                if voice.look < 0. {
                    voice.look = 0.5;
                    let rough = net.nearest(car.at.x, car.at.z, 9., Some(car.at.y)).is_none_or(|on| {
                        let road = &land.roads[on.road];
                        road.kind[((on.s / ROAD_STEP) as usize).min(road.count - 1)] > RoadKind::Hill
                    });
                    voice.loose += (f32::from(rough) - voice.loose) * 0.5;
                }
                let doppler = desk.doppler(car.at, velocity);
                let open = 0.84 * (1. - 0.6 * voice.hidden);
                if let Some(engine) = &voice.engine {
                    // No two of a kind sound quite the same, and none idles quite evenly.
                    let own = 0.95 + 0.1 * (i as f32 * 0.618).fract();
                    let hunt = 1. + 0.007 * clamp01(1.6 - d.rpm / kind.idle) * ((now * 7.1 + i as f64).sin() as f32);
                    desk.rev(engine, d.rpm * hunt, d.load * 1.15, open * kind.loud * (0.24 + 0.76 * d.load), kind.pitch * own * doppler, 0.05);
                }
                if let Some(tyres) = &mut voice.tyres {
                    desk.set(tyres, open * kind.tyres * (1. - 0.7 * voice.loose) * clamp01(car.speed.abs() / 13.), (0.72 + 0.02 * car.speed.abs()) * doppler, 0.06);
                }
                let v = car.speed.abs();
                if let Some(stones) = &mut voice.stones {
                    desk.set(stones, open * kind.tyres * 1.25 * voice.loose * clamp01(v / 8.), (0.7 + 0.03 * v) * doppler, 0.06);
                }
                if let Some(body) = &mut voice.body {
                    // Bodies made of planks and sheet iron shake on a bad road, and a little on every road.
                    desk.set(body, open * kind.body * (0.12 + 0.88 * voice.loose) * clamp01((v - 1.5) / 9.), (0.72 + 0.01 * v) * doppler, 0.08);
                }
                if let Some(turbo) = &mut voice.turbo {
                    let share = d.rpm / kind.top;
                    d.boost += (d.load * clamp01((share - 0.35) / 0.45) - d.boost) * damp(if changed { 9. } else { 2.4 }, dt);
                    desk.set(turbo, open * kind.turbo * d.boost.powf(1.5), (1500. + 3400. * d.boost + 900. * share) * doppler, 0.05);
                }
                if changed && kind.engine == EngineName::Lorry {
                    // Air behind the clutch, and the boost that is let go.
                    let rate = desk.between(1.35, 1.6);
                    desk.once(Name::AirBrake, voice.spot.strip, Hit::new(0.13, rate));
                    if d.boost > 0.3 {
                        desk.once(Name::BlowOff, voice.spot.strip, Hit::new(0.22 * d.boost, 0.8));
                    }
                }
                // The air that it pushes along arrives as it comes past.
                let (to, against) = ((car.at - scene.eye).as_vec3(), velocity - drift);
                let pace = against.length();
                if pace > 7. && now - d.passed > 2. {
                    let soon = -to.dot(against) / (pace * pace);
                    let near = (to + against * soon).length();
                    if (0.0..ALONGSIDE as f32 + 0.05).contains(&soon) && near < 9. {
                        d.passed = now;
                        let sound = desk.take(Name::PassBy);
                        let gain = kind.bulk * clamp01((pace - 5.) / 24.).powf(0.8) * (1. - near / 11.) * open;
                        desk.once(sound, voice.spot.strip, Hit::new(gain, 0.9 + 0.012 * pace.min(30.)).after((soon - ALONGSIDE as f32).max(0.)));
                    }
                }
            }
            habits(desk, d, car, kind);
            let honks = scene.drive.flow.as_ref().and_then(|f| f.vehicles.get(i)).map_or(0, |v| v.honks);
            if honks > d.honks && scene.eye.distance_squared(car.at) < HORN_REACH * HORN_REACH {
                let hidden = shelter(land, scene.eye, car.at);
                if car.name == VehicleName::Lorry as usize {
                    // Lorries play a tune.
                    let tune = desk.take(kind.horn);
                    desk.once_at(tune, Bus::World, car.at, 9., Hit::new(0.46, 1.), 0.7, hidden);
                } else {
                    let (times, seconds) = (1 + (desk.luck() * 1.12) as u8, desk.between(0.13, 0.34));
                    desk.toot(kind.horn, car.at, 9., 0.28, times, seconds, hidden);
                }
            }
            d.honks = honks;
        }
    }

    /// Gives the voices to whoever is loudest here. Those already heard keep theirs in a close contest.
    fn assign(&mut self, desk: &mut Desk, scene: &Scene) {
        self.order.clear();
        self.order.extend(scene.cars.iter().enumerate().filter(|(_, c)| c.here && !c.silent).map(|(i, car)| {
            let far = car.at.distance(scene.eye) as f32;
            (far / KINDS[car.name].loud.sqrt() * if self.drivers[i].voice.is_some() { 0.85 } else { 1. }, far, i)
        }));
        self.order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for (place, &(_, far, i)) in self.order.iter().enumerate() {
            let d = &mut self.drivers[i];
            let heard = place < VOICES && far < REACH;
            if !heard {
                if let Some(voice) = d.voice.take() {
                    voice.stop(desk);
                }
            } else if d.voice.is_none() {
                let (car, kind) = (&scene.cars[i], &KINDS[scene.cars[i].name]);
                let hidden = shelter(&scene.drive.land, scene.eye, car.at);
                let Some(spot) = desk.spot(Bus::World, kind.near, 0.4, car.at, hidden) else { continue };
                let engine = desk.engine(kind.engine, spot.strip, d.rpm);
                let tyres = desk.looped(Name::TarmacRoar, spot.strip);
                let stones = desk.looped(Name::DryGravel, spot.strip);
                let body = if kind.body > 0. { desk.looped(Name::Rattle, spot.strip) } else { None };
                let turbo = if kind.turbo > 0. { desk.tone(Wave::Sine, spot.strip) } else { None };
                d.voice = Some(Voice { spot, engine, tyres, stones, body, turbo, hidden, loose: 0., look: 0. });
            }
        }
    }
}

/// Picks a gear as a driver would, holding on to lower ones uphill. True when it changes.
fn shift(d: &mut Driver, car: &Car, kind: &Kind, velocity: Vec3, now: f64, dt: f32) -> bool {
    let (v, before) = (car.speed.abs(), d.gear);
    let climb = if v > 1. { velocity.y / v } else { 0. };
    // An engine that only idles is quiet beside one that pulls.
    let wanted = clamp01(0.3 * clamp01(v / 2.) + car.acceleration * 0.55 + climb * 7.);
    if now - d.shifted > 0.9 {
        let share = v / kind.gears[d.gear];
        if share > 0.74 + 0.2 * wanted && d.gear + 1 < kind.gears.len() {
            (d.gear, d.shifted) = (d.gear + 1, now);
        } else if share < 0.36 + 0.1 * wanted && d.gear > 0 {
            (d.gear, d.shifted) = (d.gear - 1, now);
        }
    }
    let changing = now - d.shifted < 0.3;
    let rpm = (v / kind.gears[d.gear] * kind.top).clamp(kind.idle, kind.top * 1.1);
    d.rpm += (rpm - d.rpm) * damp(if changing { 5. } else { 9. }, dt);
    d.load += (if car.struck { 0. } else if changing { 0.05 } else { wanted } - d.load) * damp(if changing { 14. } else { 4. }, dt);
    d.gear != before
}

/// Air brakes hiss when something heavy stops, and old drums groan as it does. A crash is heard from where it happened.
fn habits(desk: &mut Desk, d: &mut Driver, car: &Car, kind: &Kind) {
    let v = car.speed.abs();
    if v > 2.6 {
        (d.moving, d.groaned) = (true, false);
    }
    if kind.engine == EngineName::Lorry && d.moving {
        let strip = d.voice.as_ref().map(|v| v.spot.strip);
        if !d.groaned && v < 2.2 && car.acceleration < -0.5 {
            d.groaned = true;
            if let (Some(strip), true) = (strip, desk.luck() < 0.4) {
                let rate = desk.between(0.85, 1.15);
                desk.once(Name::BrakeGroan, strip, Hit::new(0.2, rate));
            }
        }
        if v < 0.35 {
            d.moving = false;
            if let Some(strip) = strip {
                let rate = desk.between(0.92, 1.08);
                desk.once(Name::AirBrake, strip, Hit::new(0.6, rate));
            }
        }
    }
    if car.struck && !d.struck && car.at.distance(desk.eye) < f64::from(CRASH_REACH) {
        let sound = desk.take(Name::Crash);
        desk.once_at(sound, Bus::World, car.at, 7., Hit::new(0.9, if car.name == VehicleName::Bike as usize { 1.25 } else { 0.95 }), 0.5, 0.);
    }
    d.struck = car.struck;
}
