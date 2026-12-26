//! Lightning that lights up the clouds, and now and then a bolt that comes down on a ridge.
use super::dice::Dice;
use glam::{DVec3, Vec3};

/// Bends in one bolt, and side branches with fewer of them.
const JOINTS: usize = 26;
const BRANCHES: usize = 4;
const TWIGS: usize = 8;
pub const PIECES: usize = JOINTS + BRANCHES * TWIGS;

/// A stroke that has just come down, for thunder to follow.
#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub far: f32,
    pub at: DVec3,
}

pub struct Lightning {
    /// Brightness of the whole sky at this moment.
    pub flash: f32,
    pub(super) glow: f32,
    /// From, to and width of each piece.
    pub(super) pieces: Vec<(DVec3, DVec3, f32)>,
    wait: f32,
    age: f32,
    strength: f32,
    bolt: bool,
    dice: Dice,
}

impl Default for Lightning {
    fn default() -> Self {
        Self {
            flash: 0.,
            glow: 0.,
            pieces: Vec::with_capacity(PIECES),
            wait: 6.,
            age: 10.,
            strength: 0.,
            bolt: false,
            dice: Dice::new(0x51_7c0d),
        }
    }
}

impl Lightning {
    /// `height` finds the ground at a place in the world.
    pub fn update(
        &mut self,
        thunder: f32,
        fog: f32,
        eye: DVec3,
        height: impl Fn(f64, f64) -> f64,
        dt: f32,
    ) -> Option<Stroke> {
        self.age += dt;
        if thunder > 0.08 {
            self.wait -= dt * (0.25 + thunder);
        }
        let stroke = (self.wait <= 0.).then(|| {
            self.wait = 2.5 + self.dice.next() * 13.;
            self.strike(fog, eye, height)
        });
        // It flickers: two or three strokes run down the same path.
        let beat = match self.age {
            t if t < 0.07 => 1. - t * 4.,
            t if t < 0.12 => 0.15,
            t if t < 0.2 => 0.8 - (t - 0.12) * 5.,
            t if t < 0.27 => 0.1,
            t => 0.55 * (-(t - 0.27) * 7.).exp(),
        };
        self.flash = if self.age < 1.2 {
            beat.max(0.) * self.strength
        } else {
            0.
        };
        self.glow = if self.bolt && self.age < 0.42 {
            beat.max(0.05) * 1.6
        } else {
            0.
        };
        stroke
    }

    fn strike(&mut self, fog: f32, eye: DVec3, height: impl Fn(f64, f64) -> f64) -> Stroke {
        let d = &mut self.dice;
        let far = 450. + d.next().powf(1.4) * 3600.;
        let turn = d.next() * std::f32::consts::TAU;
        let (x, z) = (
            eye.x + (turn.sin() * far) as f64,
            eye.z + (turn.cos() * far) as f64,
        );
        self.age = 0.;
        self.strength = (700. / far + 0.25).min(1.) * (0.6 + 0.4 * d.next());
        self.bolt = d.next() < 0.72 && fog < 0.5;
        let foot = DVec3::new(x, height(x, z), z);
        let stroke = Stroke { far, at: foot };
        if !self.bolt {
            return stroke;
        }
        let mut wild = |x: f32, y: f32, z: f32| {
            Vec3::new(d.even() * x, y * d.next(), d.even() * z).as_dvec3()
        };
        self.pieces.clear();
        let mut p = DVec3::new(x, foot.y.max(eye.y) + 330., z) + wild(220., 160., 220.);
        let mut joints = Vec::with_capacity(JOINTS);
        for i in 1..=JOINTS {
            let share = 1. / (JOINTS + 1 - i) as f64;
            let mut q = p.lerp(foot, share);
            if i < JOINTS {
                q += wild(34., 0., 34.);
            }
            self.pieces.push((p, q, 1.));
            joints.push(q);
            p = q;
        }
        for b in 0..BRANCHES {
            p = joints[3 + (b * 5 + (wild(0., 5., 0.).y as usize)) % (JOINTS - 12)];
            let lean = wild(34., 0., 34.);
            for i in 0..TWIGS {
                let q = p + lean + wild(20., -9., 20.) - DVec3::Y * 7.;
                self.pieces
                    .push((p, q, 0.5 * (1. - i as f32 / TWIGS as f32) + 0.12));
                p = q;
            }
        }
        stroke
    }
}
