//! Shadow maps of the sun: a few squares around the view, each coarser than the one before. They are pinned to whole
//! texels in the world, so that edges stay still while the camera moves. Mountains cast theirs through the shade map.
use super::{Camera, SHADOW};
use glam::{DVec3, Mat4, Vec3, Vec4};
use wgpu as w;

pub const CASCADES: usize = 3;
/// Metres from the eye at which each map ends.
pub const REACH: [f32; CASCADES] = [16., 62., 260.];
/// Frames between one drawing of each map and the next.
const EVERY: [u64; CASCADES] = [1, 2, 4];
/// Metres toward the light and away from it in which things may cast.
const DEEP: f32 = 420.;

#[derive(Clone, Copy, Default)]
struct Cascade {
    centre: DVec3,
    toward: Vec3,
    half: f32,
    drawn: bool,
}

pub struct Shadows {
    pub size: u32,
    pub array: w::TextureView,
    pub layers: [w::TextureView; CASCADES],
    maps: [Cascade; CASCADES],
    /// Light direction that the maps use. It moves in small steps, because every change makes edges crawl.
    toward: Vec3,
}

pub struct Placed {
    pub matrices: [Mat4; CASCADES],
    pub planes: [[Vec4; 5]; CASCADES],
    pub fresh: [bool; CASCADES],
    /// Metres that one texel covers.
    pub texel: [f32; CASCADES],
}

fn basis(toward: Vec3) -> (Vec3, Vec3) {
    // Right-handed as seen from the light. The other way round every triangle would show its back.
    let pole = if toward.y.abs() > 0.99 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let right = pole.cross(toward).normalize();
    (right, toward.cross(right))
}

impl Shadows {
    pub fn new(d: &w::Device, size: u32) -> Self {
        let texture = d.create_texture(&w::TextureDescriptor {
            label: Some("sun shadows"),
            size: w::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: CASCADES as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: SHADOW,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            size,
            array: texture.create_view(&w::TextureViewDescriptor {
                dimension: Some(w::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            layers: std::array::from_fn(|i| {
                texture.create_view(&w::TextureViewDescriptor {
                    dimension: Some(w::TextureViewDimension::D2),
                    base_array_layer: i as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            }),
            maps: Default::default(),
            toward: Vec3::ZERO,
        }
    }

    /// Decides what each map covers. `lit` is false when nothing casts a shadow worth drawing.
    pub fn place(
        &mut self,
        camera: &Camera,
        aspect: f32,
        toward: Vec3,
        frame: u64,
        lit: bool,
    ) -> Placed {
        if self.toward.dot(toward) < 0.999_999 {
            self.toward = toward;
        }
        let forward = camera.forward.normalize();
        let tan = (camera.fov.to_radians() * 0.5).tan();
        let spread = 1. + tan * tan * (1. + aspect * aspect);
        let mut out = Placed {
            matrices: [Mat4::IDENTITY; CASCADES],
            planes: [[Vec4::ZERO; 5]; CASCADES],
            fresh: [false; CASCADES],
            texel: [1.; CASCADES],
        };
        for (i, map) in self.maps.iter_mut().enumerate() {
            let near = if i == 0 { 0. } else { REACH[i - 1] * 0.9 };
            let far = REACH[i];
            // The ball around this piece of the view keeps its size however the camera turns.
            let middle = ((far + near) * 0.5 * spread).min(far);
            // Some room to spare, so that a map may lag behind for a few frames.
            let half = ((far - middle).powi(2) + far * far * (spread - 1.)).sqrt() * 1.14;
            let texel = 2. * half / self.size as f32;
            let centre = camera.eye + (forward * middle).as_dvec3();
            let due = (frame + i as u64) % EVERY[i] == 0;
            // One that lags behind is drawn at once when the camera jumps or turns quickly.
            let lagging = !map.drawn || map.centre.distance(centre) > (half * 0.1) as f64;
            if lit && (due || lagging) {
                let (right, up) = basis(self.toward);
                let snap = |axis: Vec3| {
                    let along = centre.dot(axis.as_dvec3());
                    (along / texel as f64).round() * texel as f64 - along
                };
                *map = Cascade {
                    centre: centre
                        + right.as_dvec3() * snap(right)
                        + up.as_dvec3() * snap(up),
                    toward: self.toward,
                    half,
                    drawn: true,
                };
                out.fresh[i] = true;
            }
            let half = map.half.max(1.);
            let (right, up) = basis(if map.drawn { map.toward } else { Vec3::Y });
            let at = (map.centre - camera.eye).as_vec3();
            let light = if map.drawn { map.toward } else { Vec3::Y };
            // Depth is 0 toward the light and 1 away from it.
            let row = |axis: Vec3, k: f32, add: f32| (axis * k).extend(add - axis.dot(at) * k);
            let (x, y, z) = (
                row(right, 1. / half, 0.),
                row(up, 1. / half, 0.),
                row(-light, 0.5 / DEEP, 0.5),
            );
            out.matrices[i] = Mat4::from_cols(x, y, z, Vec4::W).transpose();
            out.planes[i] = [
                (right).extend(half - right.dot(at)),
                (-right).extend(half + right.dot(at)),
                up.extend(half - up.dot(at)),
                (-up).extend(half + up.dot(at)),
                light.extend(DEEP - light.dot(at)),
            ];
            out.texel[i] = 2. * half / self.size as f32;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::camera::inside;
    use super::*;

    fn maps() -> [Cascade; CASCADES] {
        Default::default()
    }

    // The same as `place`, without a graphics card.
    struct Bare;
    impl Bare {
        fn shadows() -> Option<Shadows> {
            let gpu = super::super::Gpu::new(&super::super::Gpu::instance(), None).ok()?;
            let mut s = Shadows::new(&gpu.device, 64);
            s.maps = maps();
            s.size = 2048;
            Some(s)
        }
    }

    #[test]
    fn triangles_that_face_the_light_wind_the_same_way_as_on_screen() {
        for toward in [Vec3::new(0.3, 0.8, -0.5), Vec3::new(-0.9, 0.1, 0.4), Vec3::Y] {
            let toward = toward.normalize();
            let (right, up) = basis(toward);
            assert!(right.cross(up).distance(toward) < 1e-5, "{toward}");
        }
    }

    #[test]
    fn maps_cover_the_view_and_stand_still() {
        let Some(mut s) = Bare::shadows() else { return };
        let mut c = Camera {
            eye: DVec3::new(20_000.3, 400., -30_000.7),
            forward: Vec3::new(0.6, -0.1, -0.8).normalize(),
            ..Default::default()
        };
        let toward = Vec3::new(0.5, 0.6, 0.62).normalize();
        let a = s.place(&c, 1.78, toward, 0, true);
        assert_eq!(a.fresh, [true; 3]);
        // Corners of the view at the end of each piece lie inside its map.
        let inverse = c.matrix(1.78).inverse();
        for (i, reach) in REACH.iter().enumerate() {
            for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.), (0., 0.)] {
                let ray = inverse.project_point3(Vec3::new(x, y, 0.5));
                let p = ray * (reach / ray.dot(c.forward));
                let q = a.matrices[i].project_point3(p);
                assert!(q.x.abs() <= 1. && q.y.abs() <= 1., "{i} {q}");
                assert!((0. ..=1.).contains(&q.z));
                assert!(inside(&a.planes[i], p, p));
            }
        }
        // A fixed place keeps its position within the texel when the camera moves.
        let world = DVec3::new(20_004., 399., -30_006.);
        let texel = |m: &Placed, eye: DVec3| {
            let q = m.matrices[0].project_point3((world - eye).as_vec3());
            (q.x * 1024., q.y * 1024.)
        };
        let before = texel(&a, c.eye);
        c.eye += DVec3::new(0.37, 0.02, -0.91);
        let b = s.place(&c, 1.78, toward, 1, true);
        let after = texel(&b, c.eye);
        for (p, q) in [(before.0, after.0), (before.1, after.1)] {
            let slip = (q - p) - (q - p).round();
            assert!(slip.abs() < 0.13, "{slip}");
        }
    }
}
