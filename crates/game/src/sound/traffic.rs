//! Everyone else on the road: engines that change gear, tyres, air brakes, horns and crashes.
use super::{clamp01, damp, shelter, Scene};
use audio::bank::{EngineName, Name};
use audio::mixer::{Bus, Desk, Held, Hit, Spot};
use glam::Vec3;
use render::traffic::Car;
use sim::VehicleName;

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
}

/// In the order of `VehicleName`: bus, lorry, jeep, car, pickup, bike.
const KINDS: [Kind; 6] = [
    Kind { engine: EngineName::Lorry, idle: 560., top: 2050., gears: [2.9, 5.4, 8.8, 13.5, 20.], loud: 0.95, pitch: 0.92, near: 7., tyres: 0.34, horn: Name::HornBus },
    Kind { engine: EngineName::Lorry, idle: 580., top: 2200., gears: [2.3, 4.4, 7.4, 11.6, 18.], loud: 1., pitch: 1., near: 7., tyres: 0.34, horn: Name::HornLorry },
    Kind { engine: EngineName::Jeep, idle: 780., top: 3200., gears: [4.4, 8., 12.6, 19., 27.], loud: 0.62, pitch: 1., near: 5., tyres: 0.24, horn: Name::HornCar },
    Kind { engine: EngineName::Car, idle: 860., top: 4000., gears: [5.6, 10.4, 16., 23., 31.], loud: 0.36, pitch: 1., near: 5., tyres: 0.24, horn: Name::HornCar },
    Kind { engine: EngineName::Jeep, idle: 760., top: 3000., gears: [4.4, 8.2, 13., 19.5, 28.], loud: 0.66, pitch: 0.93, near: 5., tyres: 0.25, horn: Name::HornCar },
    Kind { engine: EngineName::Bike, idle: 980., top: 3700., gears: [5., 9., 13.6, 19., 26.], loud: 0.6, pitch: 1., near: 4.5, tyres: 0.08, horn: Name::HornBike },
];

/// Vehicles heard at once. The nearest ones win.
const VOICES: usize = 5;
const REACH: f32 = 150.;
/// How far a horn carries.
const HORN_REACH: f32 = 420.;

struct Voice {
    spot: Spot,
    engine: Option<Held>,
    tyres: Option<Held>,
    hidden: f32,
}

impl Voice {
    fn stop(self, desk: &mut Desk) {
        for held in [self.engine, self.tyres].into_iter().flatten() {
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
    shifted: f64,
    moving: bool,
    struck: bool,
    groaned: bool,
    honks: u32,
    jumps: Option<u32>,
    voice: Option<Voice>,
}

impl Driver {
    const NEW: Self = Self { gear: 0, rpm: 700., load: 0.3, shifted: 0., moving: false, struck: false, groaned: false, honks: 0, jumps: None, voice: None };
}

#[derive(Default)]
pub struct Traffic {
    drivers: Vec<Driver>,
    sorted: f32,
    turn: usize,
    order: Vec<(f32, f32, usize)>,
}

impl Traffic {
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) {
        let (land, cars, dt, now) = (&scene.drive.land, scene.cars, scene.dt, desk.now());
        self.drivers.resize_with(self.drivers.len().max(cars.len()), || Driver::NEW);
        self.sorted -= dt;
        self.turn += 1;
        // Somebody new in the same seat is another vehicle, somewhere else.
        for (d, car) in self.drivers.iter_mut().zip(cars) {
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
            shift(d, car, kind, velocity, now, dt);
            if let Some(voice) = &mut d.voice {
                // Looking for hills in the way takes a few looks at the land, so the vehicles take turns.
                if i % 4 == self.turn % 4 {
                    voice.hidden += (shelter(land, scene.eye, car.at) - voice.hidden) * 0.3;
                }
                desk.shift(&voice.spot, car.at, voice.hidden);
                let doppler = desk.doppler(car.at, velocity);
                let open = 1. - 0.6 * voice.hidden;
                if let Some(engine) = &voice.engine {
                    desk.rev(engine, d.rpm, 1., open * kind.loud * (0.42 + 0.58 * d.load), kind.pitch * doppler, 0.05);
                }
                if let Some(tyres) = &mut voice.tyres {
                    desk.set(tyres, open * kind.tyres * clamp01(car.speed.abs() / 13.), (0.72 + 0.02 * car.speed.abs()) * doppler, 0.06);
                }
            }
            habits(desk, d, car, kind);
            let honks = scene.drive.flow.as_ref().and_then(|f| f.vehicles.get(i)).map_or(0, |v| v.honks);
            if honks > d.honks && scene.eye.distance(car.at) < f64::from(HORN_REACH) {
                let hidden = shelter(land, scene.eye, car.at);
                if car.name == VehicleName::Lorry as usize {
                    // Lorries play a tune.
                    let tune = desk.take(kind.horn);
                    desk.once_at(tune, Bus::World, car.at, 9., Hit::new(0.6, 1.), 0.7, hidden);
                } else {
                    let (times, seconds) = (1 + (desk.luck() * 1.6) as u8, desk.between(0.14, 0.48));
                    desk.toot(kind.horn, car.at, 9., 0.5, times, seconds, hidden);
                }
            }
            d.honks = honks;
        }
    }

    /// Gives the voices to whoever is loudest here. Those already heard keep theirs in a close contest.
    fn assign(&mut self, desk: &mut Desk, scene: &Scene) {
        self.order.clear();
        self.order.extend(scene.cars.iter().enumerate().filter(|(_, c)| c.here).map(|(i, car)| {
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
                d.voice = Some(Voice { spot, engine, tyres, hidden });
            }
        }
    }
}

/// Picks a gear as a driver would, holding on to lower ones uphill.
fn shift(d: &mut Driver, car: &Car, kind: &Kind, velocity: Vec3, now: f64, dt: f32) {
    let v = car.speed.abs();
    let climb = if v > 1. { velocity.y / v } else { 0. };
    let wanted = clamp01(0.3 + car.acceleration * 0.55 + climb * 7.);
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
    if car.struck && !d.struck && car.at.distance(desk.eye) < f64::from(HORN_REACH) {
        let sound = desk.take(Name::Crash);
        desk.once_at(sound, Bus::World, car.at, 7., Hit::new(0.9, if car.name == VehicleName::Bike as usize { 1.25 } else { 0.95 }), 0.5, 0.);
    }
    d.struck = car.struck;
}
