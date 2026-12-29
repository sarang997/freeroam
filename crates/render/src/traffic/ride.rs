//! How a vehicle moves on its springs, worked out from where the simulation says that it is.
use crate::air::{AirLayer, Dice, Puff};
use glam::{DVec3, Mat4, Quat, Vec3};

pub const HEAVY: usize = 6;
pub const LIGHT: usize = 7;
pub const NARROW: usize = 8;
pub const BIKE: usize = 5;

/// Which wheel a vehicle has, how large, and where: metres left and forward. The front pair steers.
pub struct Wheels {
    pub shape: usize,
    pub scale: f32,
    /// Metres to the axle from the ground, and so the rolling radius.
    pub radius: f32,
    pub places: &'static [[f32; 2]],
}
/// In the order of the simulation's vehicles: bus, lorry, jeep, car, pickup, bike.
pub const WHEELS: [Wheels; 6] = [
    Wheels { shape: HEAVY, scale: 1., radius: 0.5, places: &[[1., 2.5], [-1., 2.5], [1., -2.5], [-1., -2.5]] },
    Wheels { shape: HEAVY, scale: 1., radius: 0.5, places: &[[0.95, 2.1], [-0.95, 2.1], [1., -2.1], [-1., -2.1], [0.7, -2.1], [-0.7, -2.1]] },
    Wheels { shape: LIGHT, scale: 1.03, radius: 0.36, places: &[[0.76, 1.325], [-0.76, 1.325], [0.76, -1.325], [-0.76, -1.325]] },
    Wheels { shape: LIGHT, scale: 0.8, radius: 0.28, places: &[[0.7, 1.2], [-0.7, 1.2], [0.7, -1.2], [-0.7, -1.2]] },
    Wheels { shape: LIGHT, scale: 1., radius: 0.35, places: &[[0.73, 1.475], [-0.73, 1.475], [0.73, -1.475], [-0.73, -1.475]] },
    Wheels { shape: NARROW, scale: 1., radius: 0.315, places: &[[0., 0.69], [0., -0.69]] },
];

/// Paint for each vehicle in turn.
const PAINTS: [&[u32]; 6] = [
    &[0x2f7d5b, 0x2b5f9e, 0xa83a2c, 0xc9c4b4, 0x138477, 0x652c49, 0x347e93],
    &[0xd9722e, 0x2a5fa8, 0xb3372b, 0x2f8060, 0xe0a52c, 0x70815c, 0x428595, 0x883c2c],
    &[0xf0f0ec, 0xc9bfa4, 0x5a1f22, 0x3c5a48, 0x343a42, 0x747d7b, 0xe2cfab],
    &[0xf2f2ef, 0xb3282a, 0xb9bfc4, 0x2d5f94, 0xd9d2bf, 0x393b40, 0x79979d, 0x9d4c30, 0xe7ebf0],
    &[0xf0eee8, 0x27405f, 0x8c2f26, 0x758965, 0xe6d8bf],
    &[0x17181b, 0x9c1f22, 0x24487a, 0xcc803c, 0x466150],
];

struct Spring {
    /// Natural frequency.
    hz: f32,
    /// Radians for each m/s² of cornering and of braking.
    roll: f32,
    pitch: f32,
    /// How far the middle of its movement is above the ground.
    pivot: f32,
}
const SPRINGS: [Spring; 6] = [
    Spring { hz: 0.95, roll: 0.03, pitch: 0.013, pivot: 0.7 },
    Spring { hz: 1.15, roll: 0.027, pitch: 0.012, pivot: 0.7 },
    Spring { hz: 1.5, roll: 0.022, pitch: 0.017, pivot: 0.45 },
    Spring { hz: 1.7, roll: 0.017, pitch: 0.016, pivot: 0.35 },
    Spring { hz: 1.45, roll: 0.02, pitch: 0.016, pivot: 0.45 },
    Spring { hz: 1.8, roll: 0., pitch: 0.02, pivot: 0.3 },
];

/// Metres of travel that a wheel has against its body.
const TRAVEL: f32 = 0.11;

/// One vehicle as the simulation has it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Car {
    pub here: bool,
    pub tanker: bool,
    /// Its place in the tables above.
    pub name: usize,
    /// Road, sample and side of the bay a bus has reached.
    pub boarding: Option<(usize, usize, i32)>,
    pub at: DVec3,
    pub turn: Quat,
    pub speed: f32,
    pub acceleration: f32,
    /// Goes up whenever it was put somewhere rather than driven there.
    pub jumps: u32,
    /// Thrown about by a collision.
    pub struck: bool,
    /// Its engine is off and nobody sits in it.
    pub silent: bool,
    /// Seconds for which it still flashes its headlamps.
    pub flash: f32,
    /// Indicators, left and right.
    pub signal: [bool; 2],
    /// Width, height and length.
    pub size: [f32; 3],
    pub wheelbase: f32,
    /// How far the ground under each wheel is above the plane that the vehicle stands on.
    pub ground: [f32; 6],
    /// When present the simulation already includes body roll, pitch and heave.
    pub physical_steer: Option<f32>,
    pub dents: [[f32; 4]; 2],
}

fn damp(rate: f32, dt: f32) -> f32 {
    1. - (-rate * dt).exp()
}
fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}
pub(super) fn linear(c: u32) -> Vec3 {
    let v = |k: u32| ((c >> k & 255) as f32 / 255.).powf(2.2);
    Vec3::new(v(16), v(8), v(0))
}

/// Something on a spring, with a little damping, that is pulled to where it should be.
#[derive(Clone, Copy, Debug, Default)]
struct Sprung {
    at: f32,
    rate: f32,
}
impl Sprung {
    fn pull(&mut self, wanted: f32, hz: f32, dt: f32) {
        let w = hz * std::f32::consts::TAU;
        self.rate += (w * w * (wanted - self.at) - 2. * 0.38 * w * self.rate) * dt;
        self.at += self.rate * dt;
    }
}

#[derive(Clone, Debug)]
pub struct Ride {
    pub car: Car,
    pub paint: Vec3,
    pub(super) variant: Option<super::fleet::Body>,
    pub(super) plate: u32,
    identity: u32,
    pub trim: u32,
    pub dirt: f32,
    phase: f32,
    yaw: f32,
    yaw_rate: f32,
    rolled: f32,
    spin: [f32; 6],
    steer: f32,
    /// Forward speed as it is seen, also while it slides.
    pace: f32,
    velocity: Vec3,
    roll: Sprung,
    pitch: Sprung,
    heave: Sprung,
    wheels: [f32; 6],
    pub braking: bool,
    smoke: f32,
    /// 0 to 1, for how much of it is there. Vehicles fade when they come and go.
    pub there: f32,
    /// Share of the simple model, which takes over far away.
    pub simple: f32,
    /// The same for one that stands between the camera and the player.
    pub clear: f32,
    lit: f32,
}

impl Ride {
    pub fn new(i: usize, nth: usize, name: usize) -> Self {
        let paints = PAINTS[name];
        Self {
            car: Car::default(),
            paint: linear(paints[nth % paints.len()]),
            identity: i as u32,
            variant: None,
            plate: 0,
            trim: 0,
            dirt: 0.35 + (i as f32 * 0.37).fract() * 0.65,
            phase: i as f32 * 2.4,
            yaw: 0.,
            yaw_rate: 0.,
            rolled: 0.,
            spin: [0.; 6],
            steer: 0.,
            pace: 0.,
            velocity: Vec3::ZERO,
            roll: Sprung::default(),
            pitch: Sprung::default(),
            heave: Sprung::default(),
            wheels: [0.; 6],
            braking: false,
            smoke: 0.,
            there: 0.,
            simple: 0.,
            clear: 1.,
            lit: 0.,
        }
    }

    /// Follows the simulation. Returns true when it was put somewhere else.
    pub fn follow(&mut self, car: &Car, now: f64, dt: f32) -> bool {
        let before = self.car;
        self.car = *car;
        let forward = car.turn * Vec3::Z;
        let yaw = forward.x.atan2(forward.z);
        let jumped = !before.here || before.jumps != car.jumps;
        if jumped {
            // Pool slots are reused. Keep one finish through all camera and
            // detail changes, then choose another on the next journey.
            let mut key = self.identity.wrapping_mul(0x9e3779b9) ^ car.jumps.wrapping_mul(0x85ebca6b);
            key ^= key >> 16;
            key = key.wrapping_mul(0x7feb352d);
            key ^= key >> 15;
            let colours = PAINTS[car.name];
            self.paint = linear(colours[key as usize % colours.len()]);
            self.trim = (key >> 12) % 8;
            self.dirt = 0.12 + 0.68 * (key >> 24) as f32 / 255.;
            self.variant = if car.tanker {Some(super::fleet::Body::Tanker)}else{super::fleet::Body::choose(car.name, car.at.y, key)};
            let local = car.at.y * world::REAL_HEIGHT > 900. && (key >> 20) % 4 != 0;
            self.plate = ((key >> 16) & 7) + if local { 0 } else { 8 };
            if let Some(body) = self.variant { body.finish(self, key); }
            (self.yaw, self.yaw_rate, self.steer) = (yaw, 0., 0.);
            (self.pace, self.velocity) = (car.speed, forward * car.speed);
            (self.roll, self.pitch, self.heave) = Default::default();
            self.wheels = car.ground;
            self.spin.fill(0.);
            self.braking = car.speed < 0.35;
            self.there = 0.;
        } else if dt > 1e-4 {
            let moved = (car.at - before.at).as_vec3();
            let travelled = moved.dot(forward);
            self.rolled = (self.rolled + travelled) % 1000.;
            // Outside wheels travel further. Project hub displacement onto
            // each wheel's rolling axis so a broadside slide is not a drive.
            let w = &WHEELS[car.name];
            let delta = wrap(yaw - self.yaw);
            for (spin, &[x, z]) in self.spin.iter_mut().zip(w.places) {
                let arc = travelled - delta * x;
                let distance = if z > 0. { arc / self.steer.cos().max(0.8) } else { arc };
                *spin = (*spin + distance / w.radius) % std::f32::consts::TAU;
            }
            self.velocity = self.velocity.lerp(moved / dt, damp(14., dt));
            self.pace = if car.struck { self.pace + (travelled / dt - self.pace) * damp(10., dt) } else { car.speed };
            self.yaw_rate += (wrap(yaw - self.yaw) / dt - self.yaw_rate) * damp(6., dt);
            self.yaw = yaw;
            for (up, wanted) in self.wheels.iter_mut().zip(car.ground) {
                *up += (wanted - *up) * if car.physical_steer.is_some() { 1. } else { damp(30., dt) };
            }
        }
        // A little slack between on and off stops the brake lights from flickering.
        let slack = if self.braking { -0.25 } else { -0.7 };
        // In reverse it slows down by speeding up forwards.
        let push = if self.reversing() { -car.acceleration } else { car.acceleration };
        self.braking = !car.struck && !car.silent && (push < slack || self.pace.abs() < if self.reversing() { 0.12 } else { 0.35 });
        if let Some(angle) = car.physical_steer {
            self.steer = angle;
            (self.roll, self.pitch, self.heave) = Default::default();
        } else {
            self.sway(now, dt);
        }
        jumped
    }

    /// Whether it rolls backwards with the engine in reverse, which its white lamps show.
    pub fn reversing(&self) -> bool {
        !self.car.struck && !self.car.silent && self.pace < -0.05
    }

    fn sway(&mut self, now: f64, dt: f32) {
        let car = &self.car;
        let spring = &SPRINGS[car.name];
        let bike = car.name == BIKE;
        // Wheels stay as they are while it stands.
        if self.pace.abs() > 0.25 {
            let curve = self.yaw_rate / self.pace;
            self.steer += ((curve * car.wheelbase).atan().clamp(-0.6, 0.6) - self.steer) * damp(5., dt);
        }
        let cornering = (self.pace * self.yaw_rate).clamp(-5., 5.);
        let settle = if car.struck { 0. } else { 1. };
        // Bikes lean into a bend, and everybody else out of it.
        let roll = if bike { -(cornering / 9.81).atan() } else { cornering * spring.roll } * settle;
        let pitch = -car.acceleration.clamp(-6., 4.) * spring.pitch * settle;
        let places = WHEELS[car.name].places;
        let mean = self.wheels[..places.len()].iter().sum::<f32>() / places.len() as f32;
        // Joints and patches in the road.
        let d = self.rolled;
        let rough = (self.pace.abs() / 7.).min(1.) * settle;
        let bumps = rough * ((d * 1.31 + self.phase).sin() + (d * 2.17).sin() + (d * 0.41 + self.phase * 2.).sin()) * 0.006;
        let mut left = dt.min(0.1);
        while left > 1e-6 {
            let h = left.min(1. / 120.);
            self.roll.pull(roll + rough * (d * 0.83 + self.phase).sin() * 0.005, spring.hz, h);
            self.pitch.pull(pitch + rough * (d * 1.07).sin() * 0.0032, spring.hz, h);
            self.heave.pull(mean + bumps, spring.hz * 1.2, h);
            left -= h;
        }
        // An engine that shakes at rest.
        let idle = if car.struck || car.silent { 0. } else { (1. - rough) * (now * 61. % std::f64::consts::TAU).sin() as f32 * 0.0009 };
        self.heave.at = self.heave.at.clamp(-TRAVEL, TRAVEL) + idle;
    }

    /// The body on its springs, measured from the eye.
    pub fn body(&self, base: Mat4) -> Mat4 {
        let pivot = SPRINGS[self.car.name].pivot;
        base * Mat4::from_rotation_translation(Quat::from_rotation_x(self.pitch.at) * Quat::from_rotation_z(self.roll.at), Vec3::new(0., pivot + self.heave.at, 0.)) * Mat4::from_translation(Vec3::new(0., -pivot, 0.))
    }

    pub fn base(&self, eye: DVec3) -> Mat4 {
        Mat4::from_rotation_translation(self.car.turn, (self.car.at - eye).as_vec3())
    }

    /// One wheel, measured from its vehicle. The modelled face points left, so right-hand wheels are turned around.
    pub fn wheel(&self, k: usize) -> Mat4 {
        let w = &WHEELS[self.car.name];
        let [x, z] = w.places[k];
        // Ackermann steering at the inner and outer front wheel.
        let steer = if z > 0. {
            self.steer.sin().atan2(self.steer.cos() - x * self.steer.sin() / (2. * z))
        } else { 0. };
        let mut m = Mat4::from_rotation_translation(Quat::from_rotation_y(steer) * Quat::from_rotation_x(self.spin[k]), Vec3::new(x, w.radius + self.wheels[k], z));
        if x < 0. {
            m *= Mat4::from_rotation_y(std::f32::consts::PI);
        }
        m * Mat4::from_scale(Vec3::splat(w.scale))
    }

    /// Headlamps, stop lamps, and the indicators on the left and right. `dim` is 1 at night.
    pub fn lamps(&mut self, now: f64, dim: f32) -> [f32; 4] {
        let car = &self.car;
        let dim = if car.silent { 0. } else { dim };
        // Drivers flash their headlamps when they sound the horn.
        let flash = f32::from(car.flash > 0. && (car.flash * 5.).fract() < 0.5);
        self.lit = dim.max(flash * 0.7);
        let on = (now * 1.5 + f64::from(self.phase)).fract() < 0.55;
        let amber = car.signal.map(|s| if s { if on { 3.2 } else { 0.1 } } else { 0.12 });
        [0.35 + dim * 5. + flash * 6., (if self.braking { 3.2 } else { 0.2 }) + dim * 1.1, amber[0], amber[1]]
    }

    /// How strongly its headlamps shine, from 0 to 1.
    pub fn lit(&self) -> f32 {
        self.lit
    }

    /// Dust off the tyres, and black smoke from old diesels under load.
    pub fn exhale(&mut self, air: &mut AirLayer, dice: &mut Dice, eye: DVec3, dt: f32) {
        let heavy = self.car.name < 2;
        let load = if heavy && !self.car.struck { (self.car.acceleration * 1.6 + self.velocity.y * 0.9 + 0.2).max(0.) } else { 0. };
        let dusty = (self.pace.abs() - 5.).max(0.) * if heavy { 0.32 } else { 0.16 };
        self.smoke += (load * 5. + dusty).min(9.) * dt;
        if self.smoke < 1. {
            return;
        }
        self.smoke = 0.;
        let black = load * 5. > dusty * (0.4 + dice.next());
        let places = WHEELS[self.car.name].places;
        let [x, z] = places[2.min(places.len() - 1)];
        let from = if black { Vec3::new(-0.9, 0.55, z - 1.4) } else { Vec3::new(if dice.next() < 0.5 { x } else { -x }, 0.12, z - 0.4) };
        let mut wander = || (dice.next() - 0.5) * 0.7;
        air.emit(Puff {
            at: eye + self.base(eye).transform_point3(from).as_dvec3(),
            velocity: Vec3::new(self.velocity.x * 0.3 + wander(), if black { 0.9 } else { 0.35 }, self.velocity.z * 0.3 + wander()),
            life: if black { 1.3 } else { 1.6 },
            size: if black { 0.75 } else { 1.1 },
            gravity: 0.,
            opacity: if black { (0.1 + load * 0.16).min(0.34) } else { 0.13 },
            colour: if black { Vec3::new(0.035, 0.033, 0.032) } else { Vec3::new(0.55, 0.42, 0.24) },
        });
    }

    /// One that has gone drives on for the moment in which it fades.
    pub fn coast(&mut self, dt: f32) {
        self.car.at += (self.velocity * dt).as_dvec3();
        self.rolled += self.pace * dt;
        for spin in &mut self.spin { *spin += self.pace * dt / WHEELS[self.car.name].radius; }
    }

    /// Whether it stands between the camera and the player, where it would fill the picture.
    pub fn hides(&self, eye: DVec3, own: DVec3) -> bool {
        let way = own - eye;
        let far = way.x.hypot(way.z);
        if !(4. ..40.).contains(&far) || self.car.at.distance_squared(eye) > 14. * 14. {
            return false;
        }
        let (s, c) = self.yaw.sin_cos();
        (0..).map(|k| -1. + f64::from(k) * 0.8).take_while(|a| *a < far - 2.4).any(|a| {
            let p = eye + way * (a / far) - self.car.at;
            let (x, z) = (p.x as f32, p.z as f32);
            p.y < f64::from(self.car.size[1]) + 0.4 && (x * s + z * c).abs() < self.car.size[2] / 2. + 0.3 && (x * c - z * s).abs() < self.car.size[0] / 2. + 0.3
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drives a vehicle for some seconds along a circle to the left, or straight on where `bend` is 0.
    fn driven(name: usize, speed: f32, bend: f32, acceleration: f32, seconds: f32) -> Ride {
        let mut ride = Ride::new(0, 0, name);
        let (mut at, mut yaw) = (DVec3::ZERO, 0f32);
        for k in 0..(seconds * 60.) as u32 {
            yaw += speed * bend / 60.;
            at += DVec3::new(yaw.sin().into(), 0., yaw.cos().into()) * f64::from(speed / 60.);
            let car = Car { here: true, name, at, turn: Quat::from_rotation_y(yaw), speed, acceleration, wheelbase: 2.5, size: [1.6, 1.5, 3.6], ..Car::default() };
            assert_eq!(ride.follow(&car, f64::from(k) / 60., 1. / 60.), k == 0);
        }
        ride
    }

    #[test]
    fn wheels_roll_as_far_as_the_road_goes_by() {
        let ride = driven(3, 10., 0., 0., 2.);
        assert!((ride.spin[0].cos() - (ride.rolled / WHEELS[3].radius).cos()).abs() < 0.001);
        assert!((ride.rolled - 10. * 119. / 60.).abs() < 0.01, "{}", ride.rolled);
        // The top of a wheel moves forward.
        let turned = Mat4::from_rotation_x(0.1) * glam::Vec4::Y;
        assert!(turned.z > 0.);
    }

    #[test]
    fn bodies_lean_out_of_a_bend_and_bikes_into_it() {
        // To the left is toward +X, and a turn around Z by a positive angle lifts the left side.
        let car = driven(3, 10., 0.03, 0., 4.);
        let bike = driven(BIKE, 10., 0.03, 0., 4.);
        assert!(car.roll.at > 0.02 && car.steer > 0.05, "{} {}", car.roll.at, car.steer);
        assert!(bike.roll.at < -0.2, "{}", bike.roll.at);
    }

    #[test]
    fn reversing_turns_the_wheels_back_and_lights_white_lamps() {
        let ride = driven(3, -1.4, 0.1, -0.5, 3.);
        assert!(ride.reversing() && ride.rolled < -3.5 && !ride.braking, "{}", ride.rolled);
        assert!(ride.steer > 0.1, "{}", ride.steer);
        assert!(driven(3, -1.4, 0., 1.2, 1.).braking);
    }

    #[test]
    fn braking_dips_the_nose_and_lights_the_lamps() {
        let mut ride = driven(0, 10., 0., -3., 3.);
        let nose = ride.body(Mat4::IDENTITY).transform_point3(Vec3::new(0., 0.7, 4.)).y;
        assert!(ride.braking && nose < 0.62, "{nose}");
        assert!(ride.lamps(0., 0.)[1] > 3.);
        ride.car.signal = [true, false];
        let on = (0..20).map(|k| ride.lamps(f64::from(k) * 0.1, 0.)[2]).fold(0f32, f32::max);
        assert!(on > 3. && ride.lamps(0., 0.)[3] < 0.2);
    }

    #[test]
    fn tyres_stay_on_the_ground() {
        let mut ride = driven(2, 8., 0., 0., 1.);
        let mut car = ride.car;
        car.ground = [0.08, 0., 0., -0.05, 0., 0.];
        for k in 0..60 {
            ride.follow(&car, 1. + f64::from(k) / 60., 1. / 60.);
        }
        let foot = |k| ride.wheel(k).w_axis.y - WHEELS[2].radius;
        assert!((foot(0) - 0.08).abs() < 1e-3 && (foot(3) + 0.05).abs() < 1e-3);
    }
}
