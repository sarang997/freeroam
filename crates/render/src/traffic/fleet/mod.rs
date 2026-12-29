//! Regional bodies share axle positions, springs, lamps and physics with
//! the six traffic classes. Meshes are built only when the layer is loaded.
mod coach;
mod express;
mod freight;
mod light;
pub(super) mod parking;
use super::{Ride, WHEELS};
use glam::{vec3 as v, Vec3};
use scenery::{Mesh, Picture, Vertex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Body {
    LocalBus,
    Goods,
    Taxi,
    Compact,
    Tourer,
    Express,
    Parcel,
    Tanker,
}
use Body::*;
const CATALOGUE: [Body; 8] = [LocalBus, Goods, Taxi, Compact, Tourer, Express, Parcel, Tanker];
pub(super) const COUNT: usize = CATALOGUE.len() * 2;
impl Body {
    fn class(self) -> usize {
        match self {
            LocalBus | Express => 0,
            Goods | Parcel | Tanker => 1,
            Taxi | Tourer => 2,
            Compact => 3,
        }
    }
    pub fn mesh(self) -> usize {
        super::SHAPES + self as usize * 2
    }
    /// Centre of the lens on the +X side, in body coordinates.
    pub fn lens(self, front: bool) -> Vec3 {
        match (self, front) {
            (Express, _) => v(0.94, 0.935, if front { 4.81 } else { -4.81 }),
            (LocalBus, _) => v(0.91, 0.886, if front { 4.84 } else { -4.84 }),
            (Goods | Parcel | Tanker, true) => v(0.873, 1.02, 3.85),
            (Goods | Parcel | Tanker, false) => v(0.908, 0.986, -3.82),
            (Taxi, true) => v(0.55, 0.869, 2.18),
            (Taxi, false) => v(0.765, 0.74, -2.18),
            (Compact, true) => v(0.48, 0.57, 1.86),
            (Compact, false) => v(0.65, 0.58, -1.87),
            (Tourer, true) => v(0.58, 0.73, 2.19),
            (Tourer, false) => v(0.68, 0.74, -2.20),
        }
    }
    fn make(self, fine: bool) -> Mesh {
        let mut m = Builder {
            mesh: Mesh::default(),
            fine,
        };
        match self {
            LocalBus => coach::build(&mut m),
            Goods | Parcel | Tanker => freight::build(&mut m, self),
            Express => express::build(&mut m),
            _ => light::build(&mut m, self),
        }
        m.mesh
    }
    // Select once on entry. A taxi crossing a pass must keep its body.
    pub fn choose(class: usize, height: f64, key: u32) -> Option<Self> {
        let hills = height * world::REAL_HEIGHT > 900.;
        let pick = (key >> 8) % 100;
        match class {
            0 if pick < if hills { 59 } else { 30 } => Some(LocalBus),
            0 => Some(Express),
            1 if pick < 69 => Some(Goods),
            1 => Some(Parcel),
            2 if pick < if hills { 43 } else { 20 } => Some(Taxi),
            2 if pick < if hills { 80 } else { 65 } => Some(Tourer),
            3 if pick < if hills { 71 } else { 52 } => Some(Compact),
            _ => None,
        }
    }
    pub fn finish(self, ride: &mut Ride, key: u32) {
        let palette: &[u32] = match self {
            Express => &[0x06589f, 0x3f206d, 0x03385f, 0x961843, 0x00796f],
            Tanker => &[0xf29428, 0x11778b, 0xe95b20],
            Parcel => &[0xdd6234, 0x0d7d80, 0x3676a1, 0xa82323, 0xa55b28],
            LocalBus => &[0x007349, 0x0b6546, 0x147457, 0x00614e],
            Goods => &[0x137994, 0xc43823, 0xe37224, 0x1a846a, 0x3274ac],
            Taxi => &[0xfff5db, 0xf3f2ed, 0xd9d3c6, 0xf9f9f5],
            Compact => &[
                0xce302d, 0xf0efea, 0x267ab6, 0x93a6b0, 0xb68260, 0x485668, 0xe9e6da,
            ],
            Tourer => &[0xb9c4c5, 0xf5f5ef, 0x595753, 0x854239, 0xb5afa3, 0xf9f9eb],
        };
        ride.paint = super::ride::linear(palette[key as usize % palette.len()]);
        ride.dirt *= if matches!(self, Goods | Parcel) {
            0.7
        } else {
            0.45
        };
    }
}
pub fn meshes() -> impl Iterator<Item = Mesh> {
    CATALOGUE
        .into_iter()
        .flat_map(|body| [body.make(true), body.make(false)])
}
pub fn atlas() -> anyhow::Result<Picture> {
    let mut reader = png::Decoder::new(&include_bytes!("paint.png")[..]).read_info()?;
    let mut texels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut texels)?;
    anyhow::ensure!(
        info.color_type == png::ColorType::Rgba && info.width == 1024 && info.height == 1024
    );
    Ok(Picture {
        width: info.width,
        height: info.height,
        layers: 1,
        srgb: true,
        texels,
    })
}

// Roughness, metalness (or circuit), surface tag. See traffic.wgsl.
#[derive(Clone, Copy)]
struct Mat(u32, u32, u32);
const fn solid(c: u32) -> Mat {
    Mat(c, 160 | (6 << 16), 0)
}
const fn sign(tile: u32) -> Mat {
    Mat(0xffffff, 130 | (10 << 16), tile)
}
const fn window(tile: u32) -> Mat {
    Mat(0xffffff, 24 | (8 << 16), tile)
}
const fn lamp(c: u32, circuit: u32) -> Mat {
    Mat(c, 65 | (circuit << 8) | (9 << 16), 0)
}
const PAINT: Mat = Mat(0xffffff, 75 | (55 << 8) | (7 << 16), 0);
const CHROME: Mat = Mat(0xe2e6e4, 50 | (154 << 8) | (6 << 16), 0);
const DARK: Mat = solid(0x191f24);
const BLACK: Mat = solid(0x0a1016);
const STEEL: Mat = solid(0x45505a);
const WHITE: Mat = solid(0xf5f2e4);
const GOLD: Mat = solid(0xffb526);
const FRONT: Mat = lamp(0xfff4d6, 0);
const REAR: Mat = lamp(0xf3180b, 1);
const REVERSE: Mat = lamp(0xf4f6ff, 2);
const AMBER: Mat = lamp(0xff960f, 3);
const SIDES: [f32; 2] = [-1., 1.];

struct Builder {
    mesh: Mesh,
    fine: bool,
}
impl Builder {
    // Corners start at bottom left as seen from outside. Mirrored panels
    // can be supplied in reverse order with an explicit outward direction.
    fn face(&mut self, p: [Vec3; 4], outward: Vec3, mat: Mat) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize();
        let flip = n.dot(outward) < 0.;
        let normal = if flip { -n } else { n };
        let k = self.mesh.vertices.len() as u32;
        let [b, g, r, _] = mat.0.to_le_bytes();
        let (u, v) = ((mat.2 % 4 * 256) as f32, (mat.2 / 4 * 64) as f32);
        for (at, [s, t]) in p
            .into_iter()
            .zip([[2., 62.], [254., 62.], [254., 2.], [2., 2.]])
        {
            self.mesh.vertices.push(Vertex::new(
                at.to_array(),
                normal.to_array(),
                [(u + s) / 1024., (v + t) / 1024.],
                [r, g, b, 248],
                mat.1,
            ));
        }
        let order = if flip {
            [0, 2, 1, 0, 3, 2]
        } else {
            [0, 1, 2, 0, 2, 3]
        };
        self.mesh.indices.extend(order.map(|i| k + i));
    }
    fn panel(&mut self, at: Vec3, across: Vec3, up: Vec3, mat: Mat) {
        let (a, b) = (across * 0.5, up * 0.5);
        self.face(
            [at - a - b, at + a - b, at + a + b, at - a + b],
            a.cross(b),
            mat,
        )
    }
    fn end(&mut self, at: Vec3, w: f32, h: f32, mat: Mat) {
        self.panel(at, Vec3::X * w * at.z.signum(), Vec3::Y * h, mat);
    }
    fn side(&mut self, at: Vec3, l: f32, h: f32, mat: Mat) {
        self.panel(at, -Vec3::Z * l * at.x.signum(), Vec3::Y * h, mat);
    }
    fn block(&mut self, at: Vec3, size: Vec3, mat: Mat) {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for s in SIDES {
                self.panel(
                    at + axis * size * (s * 0.5),
                    axis.zxy() * size * s,
                    axis.yzx() * size,
                    mat,
                );
            }
        }
    }
    fn bar(&mut self, a: Vec3, b: Vec3, w: f32, mat: Mat) {
        let d = (b - a).normalize();
        let u = d.any_orthonormal_vector() * w * 0.5;
        let t = d.cross(u);
        for e in [u, t, -u, -t] {
            self.panel((a + b) * 0.5 + e, d.cross(e) * 2., b - a, mat);
        }
    }
    // Rounded plan sections [height, half width, rear, nose, corner cut].
    fn shell(&mut self, rows: &[[f32; 5]], mat: Mat) {
        let ring = |[y, x, r, f, c]: [f32; 5]| {
            [
                v(-x + c, y, f),
                v(x - c, y, f),
                v(x, y, f - c),
                v(x, y, r + c),
                v(x - c, y, r),
                v(-x + c, y, r),
                v(-x, y, r + c),
                v(-x, y, f - c),
            ]
        };
        for pair in rows.windows(2) {
            let (a, b) = (ring(pair[0]), ring(pair[1]));
            for i in 0..8 {
                let j = (i + 1) % 8;
                self.face([a[i], a[j], b[j], b[i]], (a[j] - a[i]).cross(Vec3::Y), mat);
            }
        }
        for (s, row) in [(-1., rows[0]), (1., *rows.last().unwrap())] {
            let a = ring(row);
            for [i, j, k, l] in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
                self.face([a[i], a[j], a[k], a[l]], Vec3::Y * s, mat);
            }
        }
    }
    fn plate(&mut self, z: f32, y: f32, commercial: bool) {
        let s = z.signum();
        self.end(v(0., y, z), 0.54, 0.145, BLACK);
        self.end(
            v(0., y, z + s * 0.004),
            0.51,
            0.12,
            Mat(0xffffff, 130 | (11 << 16), if commercial { 16 } else { 0 }),
        );
    }
    fn mirrors(&mut self, x: f32, y: f32, z: f32, heavy: bool) {
        let h = if heavy { 0.39 } else { 0.116 };
        for s in SIDES {
            self.bar(
                v(x * s, y + 0.03, z),
                v((x + 0.18) * s, y, z - 0.045),
                0.04,
                DARK,
            );
            self.block(v((x + 0.166) * s, y, z - 0.05), v(0.177, h, 0.094), DARK);
            self.end_mirror(v((x + 0.166) * s, y, z - 0.1), h);
        }
    }
    fn end_mirror(&mut self, at: Vec3, h: f32) {
        self.panel(at, -Vec3::X * 0.15, Vec3::Y * (h - 0.028), CHROME);
    }

    // Skirts follow the axle centres. The recessed dark lining hides the
    // suspension travel while leaving the rotating tyre exposed.
    fn skirts(
        &mut self,
        body: Body,
        x: f32,
        back: f32,
        nose: f32,
        bottom: f32,
        top: f32,
        mat: Mat,
    ) {
        let w = &WHEELS[body.class()];
        let radius = w.radius + 0.065;
        let axle = w.places[0][1];
        let count = if self.fine { 12 } else { 6 };
        for s in SIDES {
            let point = |y, z| v(s * x, y, z);
            let mut prev = back;
            for z in [-axle, axle] {
                let start = z - radius;
                self.side(
                    point((top + bottom) * 0.5, (prev + start) * 0.5),
                    start - prev,
                    top - bottom,
                    mat,
                );
                let edge = |i| {
                    let a = std::f32::consts::PI * i as f32 / count as f32;
                    point(w.radius + radius * a.sin(), z - radius * a.cos())
                };
                for i in 0..count {
                    let (a, b) = (edge(i), edge(i + 1));
                    self.face([a, b, point(top, b.z), point(top, a.z)], s * Vec3::X, mat);
                    let inset = Vec3::X * s * 0.23;
                    self.face([a, b, b - inset, a - inset], -Vec3::Y, BLACK);
                    if self.fine {
                        let lip = |p: Vec3| p + (p - point(w.radius, z)) * 0.105;
                        let o = Vec3::X * s * 0.006;
                        self.face([a + o, b + o, lip(b) + o, lip(a) + o], s * Vec3::X, DARK);
                    }
                }
                prev = z + radius;
            }
            self.side(
                point((top + bottom) * 0.5, (prev + nose) * 0.5),
                nose - prev,
                top - bottom,
                mat,
            );
        }
        self.block(
            v(0., (bottom + top) * 0.5, (nose + back) * 0.5),
            v(2. * (x - 0.235), top - bottom, nose - back),
            BLACK,
        );
    }
}
use glam::Vec3Swizzles;

#[cfg(test)]
mod tests {
    use super::super::Car;
    use super::*;

    #[test]
    fn both_detail_levels_are_complete() {
        assert_eq!(atlas().unwrap().texels.len(), 1024 * 1024 * 4);
        for body in CATALOGUE {
            let near = body.make(true);
            let far = body.make(false);
            eprintln!(
                "{body:?} triangles {} / {}",
                near.indices.len() / 3,
                far.indices.len() / 3
            );
            assert!(far.indices.len() < near.indices.len());
            for m in [&near, &far] {
                assert_eq!(m.indices.len() % 3, 0);
                assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
                for v in &m.vertices {
                    assert!(v.position.iter().all(|p| p.is_finite() && p.abs() < 6.));
                    assert!(v.normal[..3].iter().any(|n| *n != 0));
                    assert!(v.uv.iter().all(|u| (0.0..=1.0).contains(u)));
                }
                for front in [true, false] {
                    let lamp = if front { FRONT } else { REAR };
                    let lens = body.lens(front);
                    assert!(m
                        .vertices
                        .iter()
                        .any(|v| v.material == lamp.1
                            && Vec3::from(v.position).distance(lens) < 0.30));
                }
                for lamp in [FRONT, REAR, REVERSE, AMBER] {
                    assert!(
                        m.vertices.iter().any(|v| v.material == lamp.1),
                        "{body:?} missing lamp {}",
                        lamp.1
                    );
                }
            }
        }
    }

    #[test]
    fn a_car_keeps_its_finish_across_elevations() {
        let mut car = Car {
            here: true,
            name: 2,
            jumps: 1,
            ..Default::default()
        };
        car.at.y = 2000. / world::REAL_HEIGHT;
        let mut ride = Ride::new(0, 0, car.name);
        ride.follow(&car, 0., 0.);
        let finish = (ride.variant, ride.paint, ride.plate, ride.trim);
        assert_eq!(ride.variant, Some(Taxi));
        car.at.y = 50.;
        ride.follow(&car, 1., 0.016);
        assert_eq!(finish, (ride.variant, ride.paint, ride.plate, ride.trim));
        car.jumps = 5;
        ride.follow(&car, 2., 0.016);
        assert_eq!(ride.variant, Some(Tourer));
    }
}
