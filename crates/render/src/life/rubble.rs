//! Small stones and dust that come down with the rocks. Nothing depends on them, so they follow simple paths of their own
//! instead of asking physics.
use crate::air::{AirLayer, Dice, Puff};
use glam::{DVec3, Vec3};

const MOST: usize = 170;
/// Seconds for which stones keep breaking off, and after which all of them lie still.
const TRICKLE: f32 = 7.;
const SETTLES: f32 = 8.;
const GRAVITY: f32 = 9.81;

/// A slope that comes down: where the first stones break off, the way down from there, and how long ago it began.
#[derive(Clone, Copy, Debug)]
pub struct Scree {
    pub at: DVec3,
    pub down: Vec3,
    pub age: f32,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Pebble {
    pub at: DVec3,
    velocity: Vec3,
    pub size: f32,
    /// Metres that it has rolled.
    pub gone: f32,
    rolls: bool,
}

pub struct Rubble {
    stones: Vec<Pebble>,
    age: Option<f32>,
    owed: f32,
    dice: Dice,
}

impl Default for Rubble {
    fn default() -> Self {
        Self { stones: Vec::with_capacity(MOST), age: None, owed: 0., dice: Dice::new(0x51_1de5) }
    }
}

impl Rubble {
    pub fn stones(&self) -> &[Pebble] {
        &self.stones
    }

    /// Dust where something struck or slid. `wet` lays it.
    pub fn puff(&mut self, air: &mut AirLayer, at: DVec3, velocity: Vec3, size: f32, opacity: f32, wet: f32) {
        let d = &mut self.dice;
        let puff = Puff {
            at,
            velocity: velocity + Vec3::new(d.even(), 0.35 + 0.5 * d.next(), d.even()) * 0.9,
            life: 2.6 + 3. * d.next(),
            size,
            gravity: -0.05,
            opacity: opacity * (1. - 0.72 * wet),
            colour: Vec3::new(0.56, 0.49, 0.41),
        };
        air.emit(puff);
    }

    /// Lets time pass. `floor` finds the ground at a place in the world.
    pub fn follow(&mut self, scree: Option<Scree>, wet: f32, air: &mut AirLayer, floor: impl Fn(f64, f64) -> f64, dt: f32) {
        let Some(s) = scree else {
            self.stones.clear();
            self.age = None;
            return;
        };
        if self.age.is_none_or(|age| s.age < age) {
            self.stones.clear();
            self.owed = 0.;
        }
        self.age = Some(s.age);
        if s.age < TRICKLE {
            self.owed += dt * if s.age < 1.3 { 34. } else { 19. };
            while self.owed >= 1. {
                self.owed -= 1.;
                let d = &mut self.dice;
                let along = (d.next() + d.next() - 1.) * (4. + 5. * s.strength);
                let at = s.at + DVec3::new(f64::from(s.down.z * along), 0., f64::from(-s.down.x * along));
                let quick = 1.5 + d.next() * 3.;
                let velocity = s.down * quick + Vec3::new(d.even() * 1.6, d.next() * 1.2, d.even() * 1.6);
                let size = 0.022 + d.next().powf(2.2) * 0.085;
                let (dusty, wide) = (d.next() < 0.75, 2.4 + d.next() * 3.2);
                if self.stones.len() < MOST {
                    self.stones.push(Pebble { at: at + DVec3::Y * 0.25, velocity, size, gone: 0., rolls: true });
                }
                if dusty {
                    self.puff(air, at, s.down * 1.8, wide, 0.8, wet);
                }
            }
        }
        self.roll(s.age, floor, dt);
    }

    fn roll(&mut self, age: f32, floor: impl Fn(f64, f64) -> f64, dt: f32) {
        if age > TRICKLE + SETTLES {
            return;
        }
        let dt = dt.min(1. / 30.);
        for p in self.stones.iter_mut().filter(|p| p.rolls) {
            p.velocity.y -= GRAVITY * dt;
            p.at += (p.velocity * dt).as_dvec3();
            p.gone += p.velocity.length() * dt;
            let ground = floor(p.at.x, p.at.z) + f64::from(p.size) * 0.6;
            if p.at.y > ground {
                continue;
            }
            p.at.y = ground;
            // The slope throws them back a little, and takes some of their speed.
            let rise = |x: f64, z: f64| (floor(p.at.x + x, p.at.z + z) - floor(p.at.x - x, p.at.z - z)) as f32 / 0.8;
            let normal = Vec3::new(-rise(0.4, 0.), 1., -rise(0., 0.4)).normalize();
            let into = p.velocity.dot(normal);
            if into < 0. {
                p.velocity -= normal * into * 1.32;
                p.velocity *= 0.94;
            }
            if p.velocity.length() < 0.35 && normal.y > 0.86 {
                p.rolls = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stones_run_down_the_slope_and_come_to_rest_on_the_road() {
        // A slope of one in one that ends on a level road.
        let floor = |x: f64, _: f64| (6. - x).max(0.);
        let mut r = Rubble::default();
        let d = &mut Dice::new(1);
        for k in 0..60 {
            r.stones.push(Pebble { at: DVec3::new(0., 6.3, f64::from(k) * 0.2), velocity: Vec3::new(2. + d.next(), 0., 0.), size: 0.05, gone: 0., rolls: true });
        }
        r.age = Some(TRICKLE);
        let dt = 1. / 60.;
        // Nothing breaks off any more, so that there is no need for a layer to draw dust.
        for k in 0..(60. * SETTLES) as i32 {
            let s = Scree { at: DVec3::ZERO, down: Vec3::X, age: TRICKLE + k as f32 * dt, strength: 1. };
            r.roll(s.age, floor, dt);
        }
        assert_eq!(r.stones.len(), 60);
        for p in &r.stones {
            assert!(p.at.y >= floor(p.at.x, 0.) && p.at.x > 5. && p.at.x < 40. && !p.rolls, "{p:?}");
        }
    }
}
