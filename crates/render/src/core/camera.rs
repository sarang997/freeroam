//! Where the picture is taken from. Positions are measured from the eye, so that they stay exact 60 km from the origin.
use glam::{DVec3, Mat4, Vec3, Vec4, Vec4Swizzles};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// World position in metres.
    pub eye: DVec3,
    pub forward: Vec3,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Metres to the near plane.
    pub near: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            eye: DVec3::ZERO,
            forward: Vec3::NEG_Z,
            fov: 56.,
            near: 0.2,
        }
    }
}

impl Camera {
    /// From places measured from the eye to the screen, with depth reversed and no far plane.
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        let up = if self.forward.y.abs() > 0.999 {
            Vec3::NEG_Z
        } else {
            Vec3::Y
        };
        Mat4::perspective_infinite_reverse_rh(self.fov.to_radians(), aspect, self.near)
            * Mat4::look_to_rh(Vec3::ZERO, self.forward.normalize(), up)
    }
}

/// Everything about this frame that decides what a layer draws.
#[derive(Clone, Debug)]
pub struct View {
    pub camera: Camera,
    pub clip_from_rel: Mat4,
    /// Side planes and near plane, with normals that point inward. Places are measured from the eye.
    pub planes: [Vec4; 5],
    /// The same for each shadow map: five planes, open toward the light.
    pub cascades: [[Vec4; 5]; super::CASCADES],
    /// Whether each shadow map is drawn anew in this frame.
    pub fresh: [bool; super::CASCADES],
    /// Radians that one pixel covers in the middle of the picture.
    pub pixel: f32,
    pub size: [u32; 2],
    /// Where the player is. Detail and shadows gather around it.
    pub focus: DVec3,
    /// Seconds since the start, and since the last frame.
    pub time: f64,
    pub dt: f32,
    /// 1 at night, when lamps and windows are lit.
    pub night: f32,
    pub light: super::Daylight,
    pub air: super::Air,
}

impl View {
    /// Moves a world position to where shaders want it.
    pub fn rel(&self, p: DVec3) -> Vec3 {
        (p - self.camera.eye).as_vec3()
    }

    /// Whether any part of a box, given in world metres, may be on screen.
    pub fn sees(&self, lo: DVec3, hi: DVec3) -> bool {
        inside(&self.planes, self.rel(lo), self.rel(hi))
    }

    /// Whether a box may throw a shadow into one of the shadow maps.
    pub fn casts(&self, cascade: usize, lo: DVec3, hi: DVec3) -> bool {
        inside(&self.cascades[cascade], self.rel(lo), self.rel(hi))
    }
}

pub fn inside(planes: &[Vec4], lo: Vec3, hi: Vec3) -> bool {
    planes.iter().all(|p| {
        let n = p.xyz();
        (lo * n).max(hi * n).element_sum() + p.w >= 0.
    })
}

/// Side planes and near plane of a projection with reversed depth.
pub fn planes_of(m: &Mat4) -> [Vec4; 5] {
    let (x, y, z, w) = (m.row(0), m.row(1), m.row(2), m.row(3));
    [w + x, w - x, w + y, w - y, w - z].map(|p| p / p.xyz().length().max(1e-12))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_keeps_what_is_ahead_and_drops_the_rest() {
        let c = Camera::default();
        let planes = planes_of(&c.matrix(1.6));
        let hit = |p: Vec3| inside(&planes, p - 1., p + 1.);
        assert!(hit(Vec3::new(0., 0., -10.)));
        assert!(hit(Vec3::new(0., 0., -40_000.)));
        assert!(!hit(Vec3::new(0., 0., 10.)));
        assert!(!hit(Vec3::new(50., 0., -10.)));
        assert!(!hit(Vec3::new(0., -50., -10.)));
    }

    #[test]
    fn positions_stay_exact_far_from_the_origin() {
        let eye = DVec3::new(31_234.567_89, 420.125, -41_987.654_321);
        let step = DVec3::new(0.001, 0., 0.);
        let v = |p: DVec3| (p - eye).as_vec3();
        assert!((v(eye + step).x - 0.001).abs() < 1e-7);
    }
}
