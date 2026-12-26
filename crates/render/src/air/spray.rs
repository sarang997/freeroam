//! What wheels throw up: dust, clods of mud, slush and water.
use super::{dice::Dice, Puff};
use glam::{DVec3, Vec3};
use world::Surface;

#[derive(Clone, Copy, Debug)]
pub struct SprayWheel {
    pub contact: bool,
    pub surface: Surface,
    /// Speed of the tread across the ground in m/s. Positive throws material backwards.
    pub slide: f32,
    pub at: DVec3,
}

struct Kind {
    colour: [f32; 3],
    /// Puffs a second for each m/s of rolling and of sliding.
    roll: f32,
    slide: f32,
    gravity: f32,
    life: f32,
    size: f32,
    opacity: f32,
}

const fn kind(colour: [f32; 3], [roll, slide, gravity, life, size, opacity]: [f32; 6]) -> Kind {
    Kind {
        colour,
        roll,
        slide,
        gravity,
        life,
        size,
        opacity,
    }
}

fn of(surface: Surface) -> Option<Kind> {
    Some(match surface {
        Surface::Gravel => kind([0.49, 0.395, 0.285], [1.35, 2.1, 0., 1.55, 1.35, 0.29]),
        Surface::Grass => kind([0.361, 0.292, 0.137], [0.22, 1.8, 0.3, 1.4, 0.95, 0.36]),
        // Only a sliding tyre smokes on tarmac.
        Surface::Tarmac => kind([0.62, 0.62, 0.63], [0., 1.3, 0., 1.15, 0.92, 0.21]),
        Surface::Mud => kind([0.09, 0.055, 0.03], [0.7, 5., 9.8, 0.75, 0.13, 0.95]),
        Surface::Soil => kind([0.496, 0.334, 0.179], [1.15, 2.5, 0., 1.6, 1.26, 0.31]),
        Surface::Sand => kind([0.652, 0.548, 0.351], [0.6, 4., 2.2, 0.9, 0.8, 0.45]),
        Surface::Snow => kind([0.93, 0.95, 0.98], [0.8, 5., 3.2, 0.9, 0.7, 0.55]),
        Surface::Slush => kind([0.7, 0.74, 0.78], [2.2, 4., 9.8, 0.6, 0.24, 0.55]),
        Surface::WetTarmac => kind([0.75, 0.78, 0.8], [1.1, 1.6, 1.6, 0.7, 0.75, 0.2]),
        Surface::Water => kind([0.78, 0.86, 0.88], [3.2, 4., 9.8, 0.7, 0.3, 0.45]),
        _ => return None,
    })
}

/// One for each truck, since every wheel remembers the part of a puff that it still owes.
#[derive(Clone, Debug, Default)]
pub struct WheelSpray {
    owed: [f32; 4],
}

impl WheelSpray {
    /// `velocity` is the truck's own. Returns how much dust was raised.
    pub fn update(
        &mut self,
        wheels: &[SprayWheel],
        velocity: Vec3,
        dt: f32,
        dice: &mut Dice,
        mut emit: impl FnMut(Puff),
    ) -> f32 {
        let speed = velocity.x.hypot(velocity.z);
        let mut raised = 0.;
        for (w, owed) in wheels.iter().zip(&mut self.owed) {
            let Some(kind) = w.contact.then(|| of(w.surface)).flatten() else {
                continue;
            };
            let slide = w.slide.abs().min(14.);
            let onset = if w.surface == Surface::Tarmac { 3. } else { 0.6 };
            let rate = (speed - 2.).max(0.) * kind.roll + (slide - onset).max(0.) * kind.slide;
            if kind.gravity < 1. {
                raised += rate;
            }
            *owed = (*owed + rate.min(38.) * dt).min(3.);
            let ahead = if speed > 0.5 {
                Vec3::new(velocity.x, 0., velocity.z) / speed
            } else {
                Vec3::ZERO
            };
            let thrown = w.slide.signum() * slide * 0.3;
            let wet = kind.gravity > 1.;
            while *owed >= 1. {
                *owed -= 1.;
                // Dust drifts after the truck, while wet ground is flung out behind and to the sides.
                let (carried, loose) = if wet { (0.45, 2.6) } else { (0.14, 0.66) };
                let scale = 0.7 + dice.next() * 0.6;
                let rise = if wet {
                    1.4 + dice.next() * (1.2 + speed * 0.16 + slide * 0.2)
                } else {
                    0.12 + dice.next() * (0.33 + 0.024 * slide)
                };
                emit(Puff {
                    at: w.at
                        + DVec3::new(
                            dice.even() as f64 * 0.24,
                            0.06,
                            dice.even() as f64 * 0.24,
                        ),
                    velocity: Vec3::new(
                        velocity.x * carried - ahead.x * thrown + dice.even() * loose,
                        rise,
                        velocity.z * carried - ahead.z * thrown + dice.even() * loose,
                    ),
                    life: kind.life * scale,
                    size: kind.size
                        * scale
                        * if wet {
                            1.
                        } else {
                            0.67 + (rate / 29.).min(0.8)
                        },
                    gravity: kind.gravity,
                    opacity: kind.opacity
                        * if wet {
                            1.
                        } else {
                            0.35 + (rate / 16.).min(0.65)
                        },
                    colour: Vec3::from(kind.colour),
                });
            }
        }
        raised
    }
}
