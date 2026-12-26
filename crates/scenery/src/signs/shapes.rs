//! The metal, posts and stones of the signs of one patch as a single mesh. What is painted on them comes from the atlas.
use super::painter::{is_cut, tone_of};
use crate::mesh::{Mesh, Vertex};
use world::{Sign, SignLook};

/// What a corner belongs to. It is in the lowest bits of `Vertex::material`, and the number of the sign in its patch is
/// from `SIGN_SHIFT` up.
///
/// `Front` and `Stone` show the picture of their sign: `uv` runs over it from its upper left corner. As long as it has not
/// been painted, `colour` stands in for it. On a `Post`, v counts metres up from the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Facet {
    Post = 0,
    Front = 1,
    Back = 2,
    Body = 3,
    Stone = 4,
}
pub const FACET: u32 = 7;
/// Posts of warnings and limits are painted in black and white, a quarter of a metre each.
pub const BANDED: u32 = 8;
pub const SIGN_SHIFT: u32 = 8;

const STEEL: [u8; 3] = [160, 163, 165];
const SHEET: [u8; 3] = [148, 151, 154];
const STONE: [u8; 3] = [226, 222, 208];
/// Metres from the front of a board to its back.
const THICK: f64 = 0.018;

type V2 = [f64; 2];
type V3 = [f64; 3];

/// Everything of these signs, measured from (x0, y0, z0).
pub fn signs_mesh(signs: &[&Sign], [x0, y0, z0]: V3) -> Mesh {
    let mut mesh = Mesh::default();
    for (n, s) in signs.iter().enumerate() {
        let mut m = Maker { mesh: &mut mesh, origin: [s.x - x0, s.y - y0, s.z - z0], fx: s.fx, fz: s.fz, sign: (n as u32) << SIGN_SHIFT };
        if s.look == SignLook::Stone {
            m.stone(s);
        } else {
            m.plate(s);
            m.posts(s);
        }
    }
    mesh
}

struct Maker<'a> {
    mesh: &'a mut Mesh,
    origin: V3,
    fx: f64,
    fz: f64,
    sign: u32,
}

impl Maker<'_> {
    /// A corner in the axes of the board: x to the right of whoever reads it, y up, z toward them.
    fn corner(&mut self, [x, y, z]: V3, n: V3, uv: V2, colour: [u8; 3], facet: u32) -> u32 {
        let (fx, fz, o) = (self.fx, self.fz, self.origin);
        let place = [o[0] + fz * x + fx * z, o[1] + y, o[2] - fx * x + fz * z].map(|v| v as f32);
        let normal = [fz * n[0] + fx * n[2], n[1], -fx * n[0] + fz * n[2]].map(|v| v as f32);
        let k = self.mesh.vertices.len() as u32;
        self.mesh.vertices.push(Vertex::new(place, normal, uv.map(|v| v as f32), [colour[0], colour[1], colour[2], 255], facet | self.sign));
        k
    }

    fn quad(&mut self, p: [V3; 4], n: V3, uv: [V2; 4], colour: [u8; 3], facet: u32) {
        let i = p.iter().zip(uv).map(|(p, at)| self.corner(*p, n, at, colour, facet)).min().unwrap_or(0);
        self.mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    /// A convex outline as a flat face at `z`, seen from the front or from behind.
    fn face(&mut self, outline: &[V2], z: f64, front: bool, uv: impl Fn(V2) -> V2, colour: [u8; 3], facet: Facet) {
        let first = self.mesh.vertices.len() as u32;
        for p in outline {
            self.corner([p[0], p[1], z], [0., 0., if front { 1. } else { -1. }], uv(*p), colour, facet as u32);
        }
        // Halving the outline again and again avoids thin triangles.
        let mut ring: Vec<u32> = (0..outline.len() as u32).collect();
        while ring.len() > 2 {
            let mut next = vec![];
            let mut k = 0;
            while k < ring.len() {
                next.push(ring[k]);
                if k + 1 < ring.len() && (k + 2 < ring.len() || ring.len() % 2 == 0) {
                    let (a, b, c) = (ring[k], ring[k + 1], ring[(k + 2) % ring.len()]);
                    if a != c {
                        self.mesh.indices.extend(if front { [first + a, first + b, first + c] } else { [first + a, first + c, first + b] });
                    }
                }
                k += 2;
            }
            ring = next;
        }
    }

    /// The narrow band around an outline.
    fn rim(&mut self, outline: &[V2], z0: f64, z1: f64, colour: [u8; 3], facet: Facet) {
        for (k, a) in outline.iter().enumerate() {
            let b = outline[(k + 1) % outline.len()];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            if l < 1e-6 {
                continue;
            }
            let n = [dy / l, -dx / l, 0.];
            self.quad([[a[0], a[1], z1], [a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1]], n, [[0., a[1]], [0.1, a[1]], [0.1, b[1]], [0., b[1]]], colour, facet as u32);
        }
    }

    fn plate(&mut self, s: &Sign) {
        let outline: Vec<V2> = outline_of(s.look, s.wide, s.tall).into_iter().map(|[x, y]| [x, y + s.up]).collect();
        let (wide, tall, up) = (s.wide, s.tall, s.up);
        let on = move |[x, y]: V2| [x / wide + 0.5, 1. - (y - up) / tall];
        self.face(&outline, THICK, true, on, tone_of(s.tone), Facet::Front);
        self.face(&outline, 0., false, on, SHEET, Facet::Back);
        self.rim(&outline, 0., THICK, SHEET, Facet::Back);
        // Rails that hold the sheet to its posts.
        let rails: &[f64] = if s.tall > 1.2 { &[0.16, 0.5, 0.84] } else if is_cut(s.look) { &[0.32, 0.66] } else { &[0.2, 0.8] };
        for share in rails {
            let y = s.up + s.tall * share;
            let half = match s.look {
                SignLook::Warning => s.wide * 0.46 * (1. - share),
                SignLook::Limit => s.wide * 0.36,
                _ => s.wide * 0.47,
            };
            self.cuboid([0., y, -0.018], [half, 0.022, 0.018], STEEL, 0, false);
        }
    }

    fn posts(&mut self, s: &Sign) {
        let banded = if s.wide <= 1.5 { BANDED } else { 0 };
        let mut beams = vec![];
        for &[x, y, z, hx, hy, hz] in &s.struts {
            if hx > hy {
                self.cuboid([x, y, z], [hx, hy, hz], STEEL, 0, true);
                beams.push([x, y, z, hx]);
            } else if hx > 0.12 {
                // The legs of a gantry are square and stand on a plate with a block of concrete.
                self.cuboid([x, y, z], [hx, hy, hz], STEEL, 0, true);
                self.cuboid([x, 0.1, z], [hx * 2.1, 0.42, hz * 2.1], [176, 172, 164], 0, true);
            } else {
                self.tube([x, y - hy, z], hx, hy * 2., banded);
            }
        }
        // Diagonals between the two chords of a gantry.
        if let [a, b] = beams[..] {
            let (low, high) = (a[1].min(b[1]), a[1].max(b[1]));
            let bays = (a[3] * 2. / (high - low)).round().max(2.) as usize;
            for k in 0..bays {
                let at = |k: usize| a[0] - a[3] + a[3] * 2. * k as f64 / bays as f64;
                let (from, to) = if k % 2 == 0 { (low, high) } else { (high, low) };
                self.strut([at(k), from, a[2]], [at(k + 1), to, a[2]], 0.045);
            }
        }
    }

    /// A box by its middle and half size.
    fn cuboid(&mut self, [x, y, z]: V3, [hx, hy, hz]: V3, colour: [u8; 3], more: u32, whole: bool) {
        for (axis, sign) in [(2, 1.), (2, -1.), (0, 1.), (0, -1.), (1, 1.), (1, -1.)] {
            if !whole && axis == 2 && sign > 0. {
                continue;
            }
            let mut n = [0.; 3];
            n[axis] = sign;
            let (u, v): (V3, V3) = match axis {
                2 => ([sign * hx, 0., 0.], [0., hy, 0.]),
                0 => ([0., 0., -sign * hz], [0., hy, 0.]),
                _ => ([hx, 0., 0.], [0., 0., -sign * hz]),
            };
            let out = [n[0] * hx, n[1] * hy, n[2] * hz];
            let at = |a: f64, b: f64| [0, 1, 2].map(|k| [x, y, z][k] + out[k] + u[k] * a + v[k] * b);
            let p = [at(-1., -1.), at(1., -1.), at(1., 1.), at(-1., 1.)];
            self.quad(p, n, p.map(|q| [q[0], q[1]]), colour, Facet::Post as u32 | more);
        }
    }

    /// A round post from its foot up, with a cap.
    fn tube(&mut self, [x, y, z]: V3, r: f64, tall: f64, more: u32) {
        const SIDES: u32 = 8;
        let facet = Facet::Post as u32 | more;
        let first = self.mesh.vertices.len() as u32;
        for k in 0..=SIDES {
            let (sn, cs) = (k as f64 / SIDES as f64 * std::f64::consts::TAU).sin_cos();
            for h in [0., tall] {
                self.corner([x + sn * r, y + h, z + cs * r], [sn, 0., cs], [k as f64 / 8., y + h], STEEL, facet);
            }
        }
        let top = self.corner([x, y + tall + r * 0.5, z], [0., 1., 0.], [0., y + tall], STEEL, facet);
        for k in 0..SIDES {
            let a = first + k * 2;
            self.mesh.indices.extend([a, a + 2, a + 3, a, a + 3, a + 1, a + 1, a + 3, top]);
        }
    }

    /// A flat bar between two points of the same depth.
    fn strut(&mut self, a: V3, b: V3, half: f64) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-6);
        let (nx, ny) = (-dy / l * half, dx / l * half);
        for z in [half, -half] {
            let [p, q] = if z > 0. { [a, b] } else { [b, a] };
            let s = z.signum();
            let corners = [[p[0] - nx * s, p[1] - ny * s, p[2] + z], [q[0] - nx * s, q[1] - ny * s, q[2] + z], [q[0] + nx * s, q[1] + ny * s, q[2] + z], [p[0] + nx * s, p[1] + ny * s, p[2] + z]];
            self.quad(corners, [0., 0., s], corners.map(|q| [q[0], q[1]]), STEEL, Facet::Post as u32);
        }
    }

    /// A milestone with a round top and softened edges.
    fn stone(&mut self, s: &Sign) {
        let (wide, tall) = (s.wide, s.tall);
        let deep = 0.15;
        let shape = |shrink: f64| -> Vec<V2> {
            let half = wide / 2. - shrink;
            let spring = tall * 0.66;
            let mut out = vec![[-half, -0.25], [half, -0.25]];
            for k in 0..=12 {
                let (sn, cs) = (k as f64 / 12. * std::f64::consts::PI).sin_cos();
                out.push([half * cs, spring + (tall - spring - shrink) * sn]);
            }
            out
        };
        let (outer, inner) = (shape(0.), shape(0.022));
        let on = move |[x, y]: V2| [x / wide + 0.5, 1. - y / tall];
        self.face(&inner, deep, true, on, STONE, Facet::Stone);
        self.face(&inner, -deep, false, on, STONE, Facet::Body);
        let edge = deep - 0.022;
        self.rim(&outer, -edge, edge, STONE, Facet::Body);
        for (z0, z1, front) in [(edge, deep, true), (-edge, -deep, false)] {
            for k in 0..outer.len() {
                let j = (k + 1) % outer.len();
                let (a, b, c, d) = (outer[k], outer[j], inner[j], inner[k]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy).max(1e-6);
                let n = [dy / l, -dx / l, if front { 1. } else { -1. }];
                let p = [[a[0], a[1], z0], [b[0], b[1], z0], [c[0], c[1], z1], [d[0], d[1], z1]];
                let p = if front { p } else { [p[1], p[0], p[3], p[2]] };
                self.quad(p, n, p.map(|q| on([q[0], q[1]])), STONE, Facet::Body as u32);
            }
        }
    }
}

/// Where the metal of a sign ends, anticlockwise from the lower left as its reader sees it. y starts at its lower edge.
pub fn outline_of(look: SignLook, wide: f64, tall: f64) -> Vec<V2> {
    match look {
        SignLook::Limit => (0..28)
            .map(|k| {
                let (sn, cs) = (k as f64 / 28. * std::f64::consts::TAU).sin_cos();
                [cs * wide * 0.47, tall * 0.5 + sn * tall * 0.47]
            })
            .collect(),
        SignLook::Warning => rounded(&[[-wide * 0.485, tall * 0.045], [wide * 0.485, tall * 0.045], [0., tall * 0.985]], tall * 0.055, 5),
        _ => {
            let (x, r) = (wide / 2., (tall * 0.07).min(0.12));
            rounded(&[[-x, 0.], [x, 0.], [x, tall], [-x, tall]], r, 4)
        }
    }
}

/// Rounds the corners of a convex shape that runs anticlockwise.
fn rounded(points: &[V2], r: f64, steps: usize) -> Vec<V2> {
    let n = points.len();
    let mut out = vec![];
    for k in 0..n {
        let (a, b, c) = (points[(k + n - 1) % n], points[k], points[(k + 1) % n]);
        let way = |p: V2, q: V2| {
            let l = (q[0] - p[0]).hypot(q[1] - p[1]);
            [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
        };
        let (d0, d1) = (way(a, b), way(b, c));
        let turn = (d0[0] * d1[1] - d0[1] * d1[0]).atan2(d0[0] * d1[0] + d0[1] * d1[1]);
        let back = r * (turn / 2.).tan();
        // The middle of the rounding lies inside, to the left of both edges.
        let from = [b[0] - d0[0] * back, b[1] - d0[1] * back];
        let middle = [from[0] - d0[1] * r, from[1] + d0[0] * r];
        let start = (from[1] - middle[1]).atan2(from[0] - middle[0]);
        for s in 0..=steps {
            let (sn, cs) = (start + turn * s as f64 / steps as f64).sin_cos();
            out.push([middle[0] + cs * r, middle[1] + sn * r]);
        }
    }
    out
}
