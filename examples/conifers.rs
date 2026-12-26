//! Rebuild the conifer atlas offline. Each tree is a 3D set of whorls with
//! drooping limbs, sprays and twigs, rasterized orthographically into RGBA.
//! R = local light, G = forward normal, B = snow catch, A = coverage.
use glam::Vec3;
const SIZE: usize = 1024;
const WIDTH: usize = SIZE * 2;
struct Tree {
    pixels: Vec<[u8; 4]>,
    depth: Vec<f32>,
    seed: u32,
    offset: usize,
}
impl Tree {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed as f32 / u32::MAX as f32
    }
    fn stroke(&mut self, a: Vec3, b: Vec3, width: f32, c: [u8; 3]) {
        let count = (a.distance(b) * 1.35).ceil() as i32;
        let r = width.ceil() as i32;
        for i in 0..=count {
            let pos = a.lerp(b, i as f32 / count.max(1) as f32);
            let cx = pos.x + 256.;
            let cy = 1000. - pos.y;
            for y in cy as i32 - r..=cy as i32 + r {
                for x in cx as i32 - r..=cx as i32 + r {
                    if !(2..510).contains(&x) || !(2..1022).contains(&y) {
                        continue;
                    }
                    if (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2) > width * width {
                        continue;
                    }
                    let k = y as usize * WIDTH + x as usize + self.offset;
                    if pos.z >= self.depth[k] {
                        self.depth[k] = pos.z;
                        self.pixels[k] = [c[0], c[1], c[2], 255];
                    }
                }
            }
        }
    }
    fn grow(&mut self, variant: usize) {
        self.offset = variant * 512;
        let width = [207., 178., 226., 198.][variant];
        let skirt = [0.12, 0.22, 0.31, 0.098][variant];
        let lift = [0.04, 0.2, -0.19, -0.08][variant];
        let trunk = |t: f32| Vec3::new((t * 6.).sin() * 3., t * 968., 0.);
        for i in 0..100 {
            let t = i as f32 * 0.01;
            self.stroke(trunk(t), trunk(t + 0.01), 8. * (1. - t) + 1., [69, 120, 5]);
        }
        let tiers = [40, 36, 31, 45][variant];
        for k in 0..tiers {
            let t = skirt + (1. - skirt) * (k as f32 + self.rand() * 0.75) / tiers as f32;
            let radius = width
                * ((1. - t) / (1. - skirt)).powf([0.81, 0.64, 0.93, 0.76][variant])
                * (0.49 + self.rand() * 0.66);
            let phase = self.rand() * std::f32::consts::TAU;
            for limb in 0..8 {
                if self.rand() < 0.19 {
                    continue;
                }
                let theta =
                    phase + (limb as f32 + self.rand() * 0.65) * std::f32::consts::FRAC_PI_4;
                let dir = Vec3::new(theta.cos(), 0., theta.sin());
                let side = Vec3::new(-dir.z, 0., dir.x);
                let origin = trunk(t) + Vec3::Y * self.rand() * 14.;
                let length = radius * (0.58 + self.rand() * 0.49) + 4.;
                let slope = lift + self.rand() * 0.33 - 0.23 + 0.36 * t;
                let point =
                    |u: f32| origin + length * u * (dir + Vec3::Y * (slope - 0.24 + 0.27 * u));
                let segments = (length * 0.14).ceil() as usize + 3;
                let exposure = self.rand() * 0.27;
                for m in 1..=segments {
                    let u = m as f32 / segments as f32;
                    let a = point(u);
                    self.stroke(
                        point((m - 1) as f32 / segments as f32),
                        a,
                        1.55 - 0.8 * u,
                        [63, 105, 12],
                    );
                    for sign in [-1., 1.] {
                        let span = (0.24 * length * (1. - u) + 6.) * (0.51 + self.rand() * 0.74);
                        let b = a + span
                            * (side * sign + dir * 0.68 + Vec3::Y * (self.rand() * 0.87 - 0.56));
                        let light = 0.14 + 0.37 * u + exposure + 0.12 * self.rand();
                        let nz = (dir.z * 0.4 + 0.5).clamp(0., 1.);
                        self.stroke(a, b, 1.3, [(light * 182.) as u8, (nz * 255.) as u8, 70]);
                        for j in 0..10 {
                            let v = j as f32 / 10.;
                            let p = a.lerp(b, v);
                            let blade = (0.5 + self.rand()) * (3.5 + span * 0.19);
                            let q = p + blade
                                * (side * (self.rand() - 0.5) * 1.3
                                    + dir * 0.41
                                    + Vec3::Y * (self.rand() * 1.42 - 0.86));
                            let value = light * (0.62 + self.rand() * 0.39 + v * 0.34);
                            let snow = (value * 0.95 + (q.y - p.y) * 0.048).clamp(0., 1.);
                            self.stroke(
                                p,
                                q,
                                0.78 + (j % 3) as f32 * 0.34,
                                [(value * 255.) as u8, (nz * 255.) as u8, (snow * 255.) as u8],
                            );
                        }
                    }
                }
            }
        }
    }
}
fn main() {
    let mut tree = Tree {
        pixels: vec![[0; 4]; WIDTH * SIZE],
        depth: vec![f32::NEG_INFINITY; WIDTH * SIZE],
        seed: 982731,
        offset: 0,
    };
    for i in 0..4 {
        tree.grow(i);
    }
    let file = std::fs::File::create("assets/materials/conifers.png").unwrap();
    let mut encoder = png::Encoder::new(file, WIDTH as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(bytemuck::cast_slice(&tree.pixels))
        .unwrap();
}
