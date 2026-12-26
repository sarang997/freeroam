//! The player's truck: engine, turbo, gears, tyres, springs, knocks and horn.
use super::{clamp01, damp, shelter, Scene};
use audio::bank::{EngineName, Name};
use audio::mixer::{Bus, Desk, Held, Hit, Spot, Strip, Wave, BONNET, EASE, OWN};
use audio::textures::TREAD_SPEED;
use glam::Vec3;
use sim::{x, TruckState, TUNING, WHEEL_STRIDE};
use std::f32::consts::TAU;
use world::Surface;

const LOOPS: [Name; 11] = [
    Name::GravelCrunch, Name::GravelRoar, Name::TarmacRoar, Name::TreadHum, Name::GrassSwish, Name::MudSquelch, Name::WaterSplash, Name::Squeal, Name::StonePings, Name::WindRush, Name::Rattle,
];

/// Shares of the wheels that stand on each kind of ground.
#[derive(Clone, Copy, Default)]
struct Ground {
    gravel: f32,
    tarmac: f32,
    grass: f32,
    mud: f32,
    water: f32,
    rock: f32,
}

impl Ground {
    fn add(&mut self, surface: Surface) {
        *match surface {
            Surface::Gravel | Surface::Sand => &mut self.gravel,
            Surface::Grass | Surface::Soil | Surface::Snow => &mut self.grass,
            Surface::Mud | Surface::Bog => &mut self.mud,
            Surface::Water | Surface::Slush => &mut self.water,
            Surface::Timber | Surface::Rock => &mut self.rock,
            Surface::Tarmac | Surface::WetTarmac | Surface::Ice => &mut self.tarmac,
        } += 0.25;
    }
}

pub struct TruckVoice {
    /// Where it is heard from while the listener is not on board.
    spot: Option<Spot>,
    engine: Option<Held>,
    loops: [Option<Held>; LOOPS.len()],
    whistle: Option<Held>,
    whine: Option<Held>,
    horn: Option<Held>,
    lengths: [f32; 4],
    velocity: Vec3,
    load: f32,
    boost: f32,
    shake: f32,
    slide: f32,
    /// Gear, low range and direction as they were.
    gears: Option<[f32; 3]>,
    pressed: bool,
    held: bool,
    moved: Option<u32>,
    wet: bool,
    quiet_until: f64,
    scraped: f64,
    hunting: f32,
    hidden: f32,
}

impl TruckVoice {
    pub fn new(_: &mut Desk) -> Self {
        Self {
            spot: None, engine: None, loops: Default::default(), whistle: None, whine: None, horn: None, lengths: [0.; 4], velocity: Vec3::ZERO, load: 0., boost: 0., shake: 0., slide: 0., gears: None,
            pressed: false, held: true, moved: None, wet: false, quiet_until: 0., scraped: 0., hunting: 0., hidden: 0.,
        }
    }

    /// Returns itself when it has to be made anew, because the listener got on or off.
    pub fn update(&mut self, desk: &mut Desk, scene: &Scene) -> Option<Self> {
        let started = self.engine.is_some();
        if started && self.spot.is_some() != scene.flying {
            return Some(std::mem::replace(self, Self::new(desk)));
        }
        let (at, turn, _) = scene.drive.shown();
        let land = &scene.drive.land;
        if !started {
            if scene.flying {
                self.hidden = shelter(land, scene.eye, at);
                self.spot = Some(desk.spot(Bus::World, 6.5, 0.35, at, self.hidden)?);
            }
            let (engine, all) = self.strips();
            self.engine = desk.engine(EngineName::Truck, engine, TUNING.engine.idle_rpm as f32);
            for (held, name) in self.loops.iter_mut().zip(LOOPS) {
                *held = desk.looped(name, all);
            }
            if !scene.flying {
                self.whistle = desk.tone(Wave::Sine, all);
                self.whine = desk.tone(Wave::Triangle, all);
            }
        }
        let (_, out) = self.strips();
        let dt = scene.dt;
        let truck = scene.drive.truck();
        let s = truck.capture_state(&scene.drive.sim.physics);
        let v = Vec3::new(s[7], s[8], s[9]);
        let pace = v.x.hypot(v.z);
        let speed = scene.drive.speed();
        let moved = self.moved.replace(scene.moved) != Some(scene.moved);
        let (mut pitch, mut level) = (1., 1.);
        if let Some(spot) = &self.spot {
            self.hidden += (shelter(land, scene.eye, at) - self.hidden) * damp(5., dt);
            desk.shift(spot, at, self.hidden);
            pitch = desk.doppler(at, v);
            level = 1. - 0.55 * self.hidden;
        }

        // Engine.
        let throttle = if s[x::DIRECTION] == -1. { s[x::BRAKE] } else { s[x::THROTTLE] };
        let rpm = (truck.rpm() as f32).max(500.);
        let shifting = s[x::SHIFT_TIMER] > 0.;
        self.load += (if shifting { 0.15 } else { throttle } - self.load) * damp(if shifting { 26. } else { 13. }, dt);
        self.boost += (throttle * clamp01((rpm - 1250.) / 1500.) - self.boost) * damp(if throttle > self.boost { 2.6 } else { 4.5 }, dt);
        self.hunting = (self.hunting + dt) % 1000.;
        // An idling diesel is never perfectly steady.
        let idle = clamp01(1. - (rpm - 800.) / 500.);
        let hunt = 1. + (0.006 * idle + 0.0015) * ((self.hunting * 5.3).sin() + (self.hunting * 8.9 + 1.).sin());
        let revs = clamp01((rpm - 750.) / 3600.);
        if let Some(engine) = &self.engine {
            desk.rev(engine, rpm * hunt, self.load, level * (0.21 + 0.2 * revs + 0.42 * self.load * (0.5 + 0.5 * revs)), pitch, 0.03);
        }
        if self.spot.is_none() {
            let to = (scene.eye - at).as_vec3();
            let facing = to.dot(turn * Vec3::Z) / to.length().max(1.);
            desk.brighten(facing * 3.5 - 0.5);
        }
        if let Some(whistle) = &mut self.whistle {
            desk.set(whistle, 0.011 * self.boost.powf(1.6), 2700. + 5200. * self.boost + rpm * 0.35, 0.05);
        }
        if let Some(whine) = &mut self.whine {
            // The transfer case sings in low range, and the axles hum along with the wheels.
            let low = s[x::LOW_RANGE] > 0.5;
            let turns = speed.abs() / (TAU * TUNING.tyre_radius as f32);
            let gain = clamp01(speed.abs() / 2.5) * (0.3 + 0.7 * self.load) * if low { 0.034 } else { 0.012 };
            desk.set(whine, gain, (turns * if low { 118. } else { 41. }).clamp(30., 1900.), 0.05);
        }

        self.roll(desk, scene, &s, out, pace, speed, level);
        if moved {
            self.quiet_until = desk.now() + 0.25;
        } else if desk.now() > self.quiet_until {
            self.knocks(desk, &s, out, pace, dt);
        }
        for (i, length) in self.lengths.iter_mut().enumerate() {
            *length = s[x::WHEELS + i * WHEEL_STRIDE];
        }
        self.velocity = v;
        self.controls(desk, &s, out, throttle);
        let hand = scene.handbrake && !scene.flying;
        if hand && !self.held {
            desk.once(Name::Handbrake, out, Hit::new(0.24, 1.));
        }
        self.held = hand;
        match (&self.horn, scene.drive.horn) {
            (None, true) => {
                self.horn = desk.looped(Name::HornOwn, out);
                if let Some(horn) = &mut self.horn {
                    desk.set(horn, 0.42 * level, 1., 0.006);
                }
            }
            (Some(_), false) => {
                if let Some(horn) = self.horn.take() {
                    desk.stop(horn, 0.05);
                }
            }
            _ => {}
        }
        None
    }

    /// Where the engine comes out, and where everything else does.
    fn strips(&self) -> (Strip, Strip) {
        self.spot.as_ref().map_or((BONNET, OWN), |s| (s.strip, s.strip))
    }

    pub fn stop(self, desk: &mut Desk) {
        for held in self.loops.into_iter().chain([self.engine, self.whistle, self.whine, self.horn]).flatten() {
            desk.stop(held, 0.12);
        }
        if let Some(spot) = self.spot {
            desk.leave(spot, 0.6);
        }
    }

    /// Tyres on whatever is under them, and air over the roof.
    #[allow(clippy::too_many_arguments)]
    fn roll(&mut self, desk: &mut Desk, scene: &Scene, s: &TruckState, out: Strip, pace: f32, speed: f32, level: f32) {
        let mut ground = Ground::default();
        let (mut slide, mut scrub, mut quick) = (0., 0., 0.);
        for (i, wheel) in scene.drive.truck().wheels.iter().enumerate() {
            let k = x::WHEELS + i * WHEEL_STRIDE;
            quick += (s[k + 1] * s[k + 1]).min(9.);
            if !wheel.contact {
                continue;
            }
            ground.add(wheel.surface);
            slide += (s[k + 2] * TUNING.tyre_radius as f32 - speed).abs().min(12.) / 4.;
            // Slip above 1 is a tyre past its best, sideways as well as along.
            scrub += clamp01((wheel.slip as f32 - 1.05) / 1.6) / 4.;
        }
        self.slide += (slide - self.slide) * damp(14., scene.dt);
        self.shake += ((quick / 4.).sqrt() - self.shake) * damp(9., scene.dt);
        let (s, shake) = (self.slide, self.shake);
        let loose = ground.gravel + ground.rock * 0.35;
        let spun = clamp01((s - 0.4) / 6.);
        let hard = ground.tarmac + ground.rock * 0.6;
        // Wind and rattles are for those on board.
        let aboard = f32::from(self.spot.is_none());
        let wanted: [(f32, f32); LOOPS.len()] = [
            (loose * clamp01(pace / 2.2) * clamp01(1.25 - pace / 15.) * 0.42, 0.72 + 0.045 * pace),
            (loose * clamp01(clamp01((pace - 2.5) / 17.) * 0.52 + spun * 0.5), 0.7 + 0.021 * (pace + s * 0.7).min(26.)),
            ((ground.tarmac + ground.rock * 0.7) * clamp01(pace / 23.).powf(1.2) * 0.58, 0.74 + 0.016 * pace),
            ((hard + loose * 0.1) * clamp01(pace / 17.) * 0.3, (pace / TREAD_SPEED as f32).clamp(0.08, 2.6)),
            (ground.grass * (clamp01(pace / 11.) * 0.5 + spun * 0.3), 0.7 + 0.022 * (pace + s * 0.5)),
            (ground.mud * (clamp01(pace / 4.) * 0.5 + spun * 0.6), 0.66 + 0.035 * (pace + s * 0.7).min(18.)),
            (ground.water * (clamp01(pace / 5.) * 0.75 + spun * 0.3), 0.72 + 0.026 * pace),
            (ground.tarmac * clamp01(pace / 3.5 + s / 6.) * clamp01(scrub * 1.7) * 0.42, 0.88 + 0.12 * clamp01(pace / 20.) + 0.08 * clamp01(scrub)),
            (aboard * ground.gravel * clamp01((pace - 4.) / 14. + spun * 0.8) * 0.55, 0.85 + 0.012 * pace),
            (aboard * clamp01(pace / 27.).powf(1.9) * 0.85, 0.7 + 0.018 * pace),
            (aboard * clamp01((shake - 0.09) / 1.1).powf(0.85) * 0.62, 0.9 + 0.12 * clamp01(shake)),
        ];
        for (held, (gain, rate)) in self.loops.iter_mut().zip(wanted) {
            if let Some(held) = held {
                desk.set(held, gain * level, rate, EASE);
            }
        }
        let wet = ground.water > 0.;
        if wet && !self.wet && pace > 2.2 {
            desk.once(Name::Plunge, out, Hit::new(level * clamp01(pace / 11.) * 0.8, (1.1 - pace * 0.012).max(0.6)));
        }
        self.wet = wet;
    }

    /// Sudden changes in how the truck moves, which must have made a noise.
    fn knocks(&mut self, desk: &mut Desk, s: &TruckState, out: Strip, pace: f32, dt: f32) {
        // Tyres can only change the speed so fast. Anything beyond that was the bodywork.
        let blow = (s[7] - self.velocity.x).hypot(s[9] - self.velocity.z) - 0.45 - 13. * dt.min(0.05);
        let now = desk.now();
        if blow > 0. {
            let hard = clamp01(blow / 5.);
            let (name, hit) = if blow > 1.1 { (Name::Crash, Hit::new(0.35 + 0.75 * hard, 1.12 - 0.22 * hard)) } else { (Name::Thump, Hit::new(0.3 + 0.3 * blow, 1.15)) };
            let sound = desk.take(name);
            desk.once(sound, out, hit);
            if pace > 1.5 && now > self.scraped {
                self.scraped = now + 0.5;
                let (sound, rate) = (desk.take(Name::Scrape), desk.between(0.9, 1.1));
                desk.once(sound, out, Hit::new(0.16 + 0.3 * hard, rate).after(0.03));
            }
            self.quiet_until = now + 0.09;
            return;
        }
        let bottom = (TUNING.suspension.droop_length - TUNING.suspension.travel) as f32 + 0.05;
        let mut dropped = 0f32;
        for (i, before) in self.lengths.iter().enumerate() {
            let k = x::WHEELS + i * WHEEL_STRIDE;
            let (length, closing) = (s[k], -s[k + 1]);
            if length < bottom && *before >= bottom && closing > 0.5 {
                dropped = dropped.max(clamp01(closing / 2.8));
            } else if closing > 1.25 && before - length > 0.012 && !self.wet {
                dropped = dropped.max(clamp01((closing - 1.) / 5.) * 0.6);
            }
        }
        if dropped > 0.04 {
            let (sound, luck) = (desk.take(Name::Thump), desk.luck());
            desk.once(sound, out, Hit::new(0.18 + 0.75 * dropped, 1.12 - 0.2 * dropped + 0.08 * luck));
            if dropped > 0.3 {
                let (sound, rate) = (desk.take(Name::Knock), desk.between(0.8, 1.2));
                desk.once(sound, out, Hit::new(0.25 * dropped, rate).after(0.012));
            }
            self.quiet_until = now + 0.1;
        }
    }

    /// Clunks that follow from what the driver and the gearbox do.
    fn controls(&mut self, desk: &mut Desk, s: &TruckState, out: Strip, throttle: f32) {
        let now = [s[x::GEAR], s[x::LOW_RANGE], s[x::DIRECTION]];
        if let Some([gear, low, direction]) = self.gears.replace(now) {
            if low != now[1] {
                desk.once(Name::Range, out, Hit::new(0.6, 1.));
            } else if direction != now[2] {
                desk.once(Name::Shift.take(0), out, Hit::new(0.5, 0.86));
            } else if gear != now[0] {
                let rate = desk.between(0.95, 1.05);
                desk.once(Name::Shift.take(u16::from(now[0] < gear)), out, Hit::new(0.2 + 0.18 * self.load, rate));
            }
            if self.pressed && throttle < 0.3 {
                self.pressed = false;
                if self.boost > 0.42 {
                    let rate = desk.between(0.9, 1.1);
                    desk.once(Name::BlowOff, out, Hit::new(0.24 * self.boost, rate));
                }
            }
        }
        self.pressed |= throttle > 0.7;
    }
}
