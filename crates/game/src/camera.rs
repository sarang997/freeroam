//! Follows behind the truck with a level horizon. The mouse swings it around and the wheel zooms.
use glam::{DVec3, Quat, Vec3};

struct Boom {
    back: f32,
    up: f32,
}
const DISTANCES: [Boom; 3] = [
    Boom { back: 6.4, up: 2.3 },
    Boom { back: 9.2, up: 3.4 },
    Boom { back: 4.6, up: 1.7 },
];
const ZOOM: (f32, f32) = (0.55, 2.4);
/// The farthest that it goes while the truck rests, to take in the country around.
const RESTING: f32 = 5.;
/// Closest the camera comes to the middle of the truck, which keeps it outside the bodywork.
const NEAREST: f32 = 3.9;
/// Lowest and highest angle of the boom, in radians.
const ELEVATION: (f32, f32) = (-0.06, 1.38);
/// After this long without mouse movement a moving truck gets its forward view back.
const RECENTRE_SECONDS: f32 = 2.5;

fn damp(rate: f32, dt: f32) -> f32 {
    1. - (-rate * dt).exp()
}
fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

/// What the camera must not go through. Places are in the world.
pub trait Surroundings {
    /// Metres that a ray may go before it meets something solid that stands still, at most `far`.
    fn cast(&self, from: DVec3, toward: Vec3, far: f64) -> f64;
    /// Height of the ground, or of the water where that is higher.
    fn floor(&self, x: f64, z: f64) -> (f64, f64);
}

#[derive(Clone, Copy, Default)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    zoom: f32,
}

pub struct ChaseCamera {
    pub eye: DVec3,
    pub forward: Vec3,
    pub fov: f32,
    target: DVec3,
    mode: usize,
    yaw: f32,
    slope: f32,
    back: f32,
    up: f32,
    clearance: f32,
    look_ahead: f32,
    height: f64,
    /// What the mouse has asked for, and the eased values that are drawn.
    wanted: Orbit,
    orbit: Orbit,
    idle: f32,
    /// The truck stands with its engine off.
    pub resting: bool,
}

impl Default for ChaseCamera {
    fn default() -> Self {
        let level = Orbit {
            zoom: 1.,
            ..Default::default()
        };
        Self {
            eye: DVec3::ZERO,
            forward: Vec3::Z,
            fov: 56.,
            target: DVec3::ZERO,
            mode: 0,
            yaw: 0.,
            slope: 0.,
            back: DISTANCES[0].back,
            up: DISTANCES[0].up,
            clearance: 1.,
            look_ahead: 2.,
            height: 0.,
            wanted: level,
            orbit: level,
            idle: 0.,
            resting: false,
        }
    }
}

impl ChaseCamera {
    pub fn cycle(&mut self) {
        self.mode = (self.mode + 1) % DISTANCES.len();
        self.wanted.zoom = 1.;
    }

    /// Swings the view. Angles are in radians: positive yaw looks left and positive pitch looks down.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.wanted.yaw += yaw;
        self.wanted.pitch = (self.wanted.pitch + pitch).clamp(-0.95, 1.15);
        self.idle = 0.;
    }

    /// Above 1 moves away and below 1 moves closer.
    pub fn zoom_by(&mut self, factor: f32) {
        self.wanted.zoom = (self.wanted.zoom * factor).clamp(ZOOM.0, if self.resting { RESTING } else { ZOOM.1 });
    }

    /// Jumps straight behind the truck, after a spawn or recovery.
    pub fn snap(&mut self, at: DVec3, rotation: Quat, around: &impl Surroundings) {
        let f = rotation * Vec3::Z;
        self.yaw = f.x.atan2(f.z);
        self.slope = f.y;
        self.clearance = 1.;
        self.height = at.y;
        for o in [&mut self.wanted, &mut self.orbit] {
            (o.yaw, o.pitch) = (0., 0.);
        }
        self.update(at, rotation, 0., 1., around);
    }

    pub fn update(
        &mut self,
        at: DVec3,
        rotation: Quat,
        speed: f32,
        dt: f32,
        around: &impl Surroundings,
    ) {
        let f = rotation * Vec3::Z;
        // Near vertical the heading is meaningless, so hold the last one.
        if f.x.hypot(f.z) > 0.3 {
            self.yaw += wrap(f.x.atan2(f.z) - self.yaw) * damp(3.6, dt);
            self.slope += (f.y.clamp(-0.6, 0.6) - self.slope) * damp(2.2, dt);
        }
        self.ease(speed, dt);

        let mode = &DISTANCES[self.mode];
        let pace = (speed.abs() / 22.).min(1.);
        self.back += (mode.back * (1. + pace * 0.18) - self.back) * damp(5., dt);
        self.up += (mode.up - self.up) * damp(5., dt);
        self.look_ahead += (2.2 + pace * 5. - self.look_ahead) * damp(3., dt);
        // Suspension bob is filtered out, while falls and climbs are followed closely.
        let gap = at.y - self.height;
        self.height += gap * damp(6. + gap.abs() as f32 * 14., dt) as f64;

        // 1 when looking ahead, −1 when looking back at the grille.
        let facing = self.orbit.yaw.cos();
        // Driving frames the road. Looking around pivots on the truck, so both biases fade as the view turns or closes in.
        let trail = facing.max(0.).powi(2)
            * (1. - self.orbit.pitch.abs() / 0.8).max(0.)
            * ((self.orbit.zoom - 0.5) * 2.).clamp(0., 1.);
        self.target = DVec3::new(at.x, self.height + 0.6 + trail as f64 * 0.55, at.z);
        // Part of the slope tilts the boom, which keeps the road ahead in frame on climbs.
        let rise = self.up - self.slope * self.back * 0.55 * facing;
        let asked = rise.atan2(self.back) + self.orbit.pitch;
        let elevation = asked.clamp(ELEVATION.0, ELEVATION.1);
        let length = (rise.hypot(self.back) * self.orbit.zoom).max(NEAREST);
        let yaw = self.yaw + self.orbit.yaw;
        let away = Vec3::new(
            -yaw.sin() * elevation.cos(),
            elevation.sin(),
            -yaw.cos() * elevation.cos(),
        );
        let clear = around.cast(self.target, away, length as f64 + 0.4) as f32;
        let free = ((clear - 0.4) / length).max(1. / length).min(1.);
        // Pull in quickly when something blocks the view and ease back out.
        let rate = if free < self.clearance { 22. } else { 2.5 };
        self.clearance += (free - self.clearance) * damp(rate, dt);

        let reach = length * self.clearance;
        self.eye = self.target + (away * reach).as_dvec3();
        let (ground, water) = around.floor(self.eye.x, self.eye.z);
        self.eye.y = self.eye.y.max(ground + 0.5).max(water + 0.45);
        let ahead = self.look_ahead * trail;
        // Once the boom is as low as it goes, further upward movement tilts the view to the sky.
        let skyward = (elevation - asked).clamp(0., 0.85).tan() * reach;
        let look = self.target
            + Vec3::new(
                self.yaw.sin() * ahead,
                self.slope * ahead * 0.9 + trail * 0.25 + skyward,
                self.yaw.cos() * ahead,
            )
            .as_dvec3();
        self.forward = (look - self.eye).as_vec3().normalize_or(self.forward);
        self.fov = 56. + pace * 8.;
    }

    fn ease(&mut self, speed: f32, dt: f32) {
        let (wanted, orbit) = (&mut self.wanted, &mut self.orbit);
        if !self.resting {
            wanted.zoom = wanted.zoom.min(ZOOM.1);
        }
        self.idle += dt;
        if self.idle > RECENTRE_SECONDS && speed.abs() > 2.5 {
            // Unwind the short way round.
            let turns = wanted.yaw - wrap(wanted.yaw);
            wanted.yaw -= turns;
            orbit.yaw -= turns;
            let k = damp(1.7, dt);
            wanted.yaw -= wanted.yaw * k;
            wanted.pitch -= wanted.pitch * k;
        }
        let follow = damp(26., dt);
        orbit.yaw += (wanted.yaw - orbit.yaw) * follow;
        orbit.pitch += (wanted.pitch - orbit.pitch) * follow;
        orbit.zoom += (wanted.zoom - orbit.zoom) * damp(9., dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat {
        wall: f64,
    }
    impl Surroundings for Flat {
        fn cast(&self, _: DVec3, _: Vec3, far: f64) -> f64 {
            far.min(self.wall)
        }
        fn floor(&self, _: f64, _: f64) -> (f64, f64) {
            (100., f64::NEG_INFINITY)
        }
    }
    const AT: DVec3 = DVec3::new(30_000., 100.8, -20_000.);

    #[test]
    fn stands_behind_the_truck_and_looks_along_the_road() {
        let mut c = ChaseCamera::default();
        for turn in [0., 1.2, -2.6] {
            let q = Quat::from_rotation_y(turn);
            c.snap(AT, q, &Flat { wall: 99. });
            let ahead = q * Vec3::Z;
            let behind = (c.eye - AT).as_vec3();
            assert!(behind.dot(ahead) < -4. && c.forward.dot(ahead) > 0.85);
            assert!((1. ..5.).contains(&behind.y));
        }
    }

    #[test]
    fn comes_closer_before_a_wall_and_stays_above_the_ground() {
        let mut c = ChaseCamera::default();
        c.snap(AT, Quat::IDENTITY, &Flat { wall: 99. });
        let far = c.eye.distance(AT);
        for _ in 0..60 {
            c.update(AT, Quat::IDENTITY, 0., 1. / 60., &Flat { wall: 2.4 });
        }
        assert!(c.eye.distance(AT) < far - 3.);
        c.turn(0., -5.);
        for _ in 0..60 {
            c.update(AT, Quat::IDENTITY, 0., 1. / 60., &Flat { wall: 99. });
            assert!(c.eye.y >= 100.5);
        }
        assert!(c.forward.y > 0.2, "looks up to the sky");
    }

    #[test]
    fn a_resting_truck_is_seen_from_farther_away() {
        let mut c = ChaseCamera::default();
        let open = Flat { wall: 99. };
        c.snap(AT, Quat::IDENTITY, &open);
        let mut far = |resting| {
            c.resting = resting;
            c.zoom_by(100.);
            (0..120).for_each(|_| c.update(AT, Quat::IDENTITY, 0., 1. / 60., &open));
            c.eye.distance(AT)
        };
        let (driving, resting) = (far(false), far(true));
        assert!(resting > driving * 1.8);
        assert!((far(false) - driving).abs() < 0.2);
    }

    #[test]
    fn the_mouse_wins_until_the_truck_has_driven_on_for_a_while() {
        let mut c = ChaseCamera::default();
        let open = Flat { wall: 99. };
        c.snap(AT, Quat::IDENTITY, &open);
        c.turn(2.2, 0.);
        let run = |c: &mut ChaseCamera, seconds: f32, speed| {
            for _ in 0..(seconds * 60.) as usize {
                c.update(AT, Quat::IDENTITY, speed, 1. / 60., &open);
            }
        };
        run(&mut c, 4., 0.);
        assert!(c.forward.z < 0., "a parked truck keeps the view");
        run(&mut c, 6., 12.);
        assert!(c.forward.z > 0.9);
    }
}
