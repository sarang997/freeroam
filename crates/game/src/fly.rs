//! A camera that goes anywhere, with the same keys as the Atlas viewer.
use glam::{DVec3, Vec3};
use world::Land;

/// Metres that stay between the eye and the ground.
const CLEAR: f64 = 1.7;
/// How far above the lowest and highest land one may go, and how near to the edge of the map.
const CEILING: f64 = 45_000.;
const MARGIN: f64 = 300.;
const SPEEDS: (f32, f32) = (3., 1800.);
/// Shift goes this much faster.
const BOOST: f32 = 5.;

/// What the hands ask for: right, up and ahead from -1 to 1, and turns to the right and upward in radians.
#[derive(Clone, Copy, Default)]
pub struct Wish {
    pub go: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub boost: bool,
}

#[derive(Clone)]
pub struct Fly {
    pub eye: DVec3,
    /// 0 looks north, and more turns right.
    pub yaw: f32,
    pub pitch: f32,
    /// Degrees from the top of the picture to its bottom.
    pub fov: f32,
    pub speed: f32,
    velocity: Vec3,
}

impl Fly {
    pub fn new(eye: DVec3, forward: Vec3) -> Self {
        Self { eye, yaw: forward.x.atan2(-forward.z), pitch: forward.y.clamp(-1., 1.).asin(), fov: 57., speed: 60., velocity: Vec3::ZERO }
    }

    pub fn forward(&self) -> Vec3 {
        let ((s, c), (y, r)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        Vec3::new(s * r, y, -c * r)
    }

    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(-1.569, 1.569);
    }

    pub fn faster(&mut self, by: f32) {
        self.speed = (self.speed * by).clamp(SPEEDS.0, SPEEDS.1);
    }

    pub fn update(&mut self, wish: Wish, dt: f32, land: &Land) {
        self.turn(wish.yaw, wish.pitch);
        let right = Vec3::new(self.yaw.cos(), 0., self.yaw.sin());
        let toward = (right * wish.go.x + Vec3::Y * wish.go.y + self.forward() * wish.go.z).normalize_or_zero();
        let wanted = toward * self.speed * if wish.boost { BOOST } else { 1. };
        // Starts and stops softly.
        self.velocity = self.velocity.lerp(wanted, 1. - (-dt * 9.).exp());
        self.eye += (self.velocity * dt).as_dvec3();
        let b = &land.bounds;
        self.eye.x = self.eye.x.clamp(b.x0 + MARGIN, b.x1 - MARGIN);
        self.eye.z = self.eye.z.clamp(b.z0 + MARGIN, b.z1 - MARGIN);
        let ground = land.height_at(self.eye.x, self.eye.z, &[]).max(land.lake_at(self.eye.x, self.eye.z));
        self.eye.y = self.eye.y.clamp(ground + CLEAR, CEILING);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_where_it_looks_and_stays_above_the_ground() {
        let land = Land::load(include_bytes!("../../../assets/himachal.world")).unwrap();
        for look in [Vec3::X, Vec3::Z, -Vec3::Z, Vec3::new(0.6, -0.5, 0.62).normalize()] {
            let mut fly = Fly::new(DVec3::new(-1372., 2000., -13992.), look);
            assert!((fly.forward() - look).length() < 1e-3, "{look}");
            let from = fly.eye;
            (0..60).for_each(|_| fly.update(Wish { go: Vec3::Z, ..Default::default() }, 1. / 60., &land));
            assert!((fly.eye - from).as_vec3().normalize().dot(look) > 0.999);
        }
        // Right is to the right.
        let mut fly = Fly::new(DVec3::new(-1372., 2000., -13992.), -Vec3::Z);
        fly.update(Wish { go: Vec3::X, ..Default::default() }, 0.1, &land);
        assert!(fly.eye.x > -1372.);
        // Straight down at full speed, and then to the end of the world.
        fly.faster(1e9);
        fly.turn(0., -9.);
        for ahead in [600, 6000] {
            for _ in 0..ahead {
                fly.update(Wish { go: Vec3::Z, boost: true, ..Default::default() }, 1. / 60., &land);
                assert!(fly.eye.is_finite() && fly.eye.y >= land.height_at(fly.eye.x, fly.eye.z, &[]) + CLEAR - 0.01);
            }
            fly.turn(0.4, 1.5);
        }
        assert!(fly.eye.x <= land.bounds.x1 && fly.eye.z >= land.bounds.z0);
    }
}
