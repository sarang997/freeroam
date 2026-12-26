use crate::{terrain::Terrain, world::World};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum View {
    Landscape,
    Relief,
    Levels,
    Wire,
}
#[derive(Clone, Copy)]
pub struct Camera {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub speed: f32,
}
impl Camera {
    pub fn forward(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        let (y, r) = self.pitch.sin_cos();
        Vec3::new(s * r, y, -c * r)
    }
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        // Reverse Z: near 1, distant horizon approaches 0. Avoid precision
        // loss when a single shot spans a few metres to tens of kilometres.
        Mat4::perspective_infinite_reverse_rh(self.fov.to_radians(), aspect, 0.25)
            * Mat4::look_to_rh(Vec3::ZERO, self.forward(), Vec3::Y)
    }
    pub fn constrain(&mut self, t: &Terrain) {
        let at = self.pos.xz().clamp(t.origin, t.origin + t.extent());
        self.pos.x = at.x;
        self.pos.z = at.y;
        self.pos.y = self.pos.y.clamp(t.height(at) + 3., 45000.);
        self.pitch = self.pitch.clamp(-1.569, 1.569);
    }
    pub fn fly(&mut self, axes: Vec3, dt: f32, t: &Terrain) {
        let dir = self.forward();
        let right = dir.cross(Vec3::Y).normalize();
        self.pos += (dir * axes.z + right * axes.x + Vec3::Y * axes.y) * dt * self.speed;
        self.constrain(t);
    }
}
#[derive(Clone)]
pub struct Scene {
    pub camera: Camera,
    pub place: usize,
    pub hour: f32,
    pub haze: f32,
    pub clouds: f32,
    pub snow: f32,
    pub view: View,
    pub seconds: f32,
    pub wind: f32,
    pub quality: f32,
    pub trees: bool,
    pub mist: f32,
}
impl Scene {
    pub fn new(world: &World, t: &Terrain) -> Self {
        let mut s = Self {
            camera: Camera {
                pos: Vec3::ZERO,
                yaw: 0.,
                pitch: 0.,
                speed: 140.,
                fov: 57.,
            },
            place: 0,
            hour: 8.4,
            haze: 0.82,
            clouds: 0.38,
            snow: 3950.,
            view: View::Landscape,
            seconds: 0.,
            wind: 1.,
            quality: 1.,
            trees: true,
            mist: 0.19,
        };
        s.visit(world, t, world.find("Manali").unwrap_or(0));
        s
    }
    pub fn weather(&mut self, preset: Weather) {
        (self.clouds, self.haze, self.mist, self.snow, self.wind) = match preset {
            Weather::Clear => (0.12, 0.65, 0., 4150., 0.65),
            Weather::Valley => (0.38, 0.82, 0.19, 3950., 1.),
            Weather::Mist => (0.77, 1.25, 0.97, 3900., 1.5),
            Weather::Winter => (0.58, 0.95, 0.28, 1860., 2.),
        };
    }
    pub fn visit(&mut self, w: &World, t: &Terrain, i: usize) {
        self.camera.fov = 57.;
        self.place = i;
        let p = &w.places[i];
        let (yaw, lift, pitch) = match p.name.as_str() {
            "Manali" => (0.13, 225., -0.22),
            "Kullu" => (0.18, 235., -0.25),
            "Rohtang La" => (-0.42, 195., -0.23),
            "Kaza" => (-0.80, 295., -0.27),
            "Malana" => (-2.8, 245., -0.28),
            "Delhi" => (0.05, 1400., -0.7),
            _ => {
                let center = t.origin + t.extent() * 0.5;
                let delta = center - p.at;
                (
                    if p.at.distance(center) > 17500. {
                        delta.x.atan2(-delta.y)
                    } else {
                        0.
                    },
                    265.,
                    -0.28,
                )
            }
        };
        self.camera.pos = Vec3::new(p.at.x, t.height(p.at) + lift, p.at.y);
        self.camera.yaw = yaw;
        self.camera.pitch = pitch;
        self.camera.constrain(t);
    }
    /// Low-altitude reference shot along the Beas upstream of Manali.
    pub fn river(&mut self, t: &Terrain) {
        self.camera.pos = Vec3::new(-250., 403., -19642.);
        self.camera.pitch = -0.13;
        self.camera.yaw = -0.53;
        self.camera.speed = 25.;
        self.camera.fov = 63.;
        self.camera.constrain(t);
    }
    pub fn aerial(&mut self, t: &Terrain) {
        let p = t.origin + t.extent() * 0.5;
        self.camera.pos = Vec3::new(p.x, 42500., p.y);
        self.camera.yaw = 0.;
        self.camera.pitch = -1.569;
        self.camera.fov = 76.;
    }
    pub fn jump(&mut self, t: &Terrain, at: Vec2) {
        self.camera.fov = 57.;
        self.camera.pos = Vec3::new(at.x, t.height(at) + 350., at.y);
        self.camera.pitch = -0.36;
        self.camera.constrain(t);
    }
}

/// Reference Kullu to Manali flight. The viewer and benchmark follow the same path.
pub fn fly_valley(s: &mut Scene, w: &World, t: &Terrain, u: f32) {
    let place = |name| &w.places[w.find(name).unwrap()];
    let (a, b) = (place("Kullu"), place("Manali"));
    let road = &w.roads[a.road];
    let sample = |u: f32| {
        let x = a.sample as f32 + u.clamp(0., 1.) * (b.sample - a.sample) as f32;
        let i = (x as usize).min(road.x.len() - 2);
        let at = |i: usize| Vec2::new(road.x[i], road.z[i]);
        at(i).lerp(at(i + 1), x - i as f32)
    };
    // Smooth the flight path over several bends. The camera should not
    // inherit every kink and grade change in the road survey.
    let track = |u: f32| {
        let mut point = Vec2::ZERO;
        for i in -4i32..=4 {
            point += sample(u + i as f32 * 0.004) * (5 - i.abs()) as f32;
        }
        point / 25.
    };
    let p = track(u);
    let dir = track(u + 0.085) - track(u - 0.04);
    let lift = (t.height(track(u - 0.016)) + t.height(track(u + 0.016)) + 2. * t.height(p)) * 0.25;
    s.camera.pos = Vec3::new(p.x, lift + 195., p.y);
    s.camera.yaw = dir.x.atan2(-dir.y);
    s.camera.pitch = -0.29;
    s.camera.constrain(t);
}

#[derive(Clone, Copy)]
pub enum Weather {
    Clear,
    Valley,
    Mist,
    Winter,
}
