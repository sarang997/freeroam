//! Gathers the triangles of everything built on one patch of land.
use super::skins::{CUT_FROM, CUT_TO};
use crate::mesh::{pack_normal, Mesh, Vertex};
use std::ops::Range;

pub type Rgb = [u8; 3];
pub type V3 = [f64; 3];

/// Faces that never shine, those that do so after dusk, and those that always do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Glow {
    #[default]
    None = 0,
    Dusk = 1,
    Always = 2,
    /// The inside of an open shop, lit all over by its own lamps after dusk.
    Room = 3,
}

/// What `Vertex::material` holds, for meshes and for the units of the kit alike.
pub mod material {
    pub const SKIN: u32 = 0xff;
    /// Number of the building, by which its windows are lit.
    pub const SEED_SHIFT: u32 = 8;
    pub const GLOSS_SHIFT: u32 = 16;
    /// Inside a tunnel, where neither sun nor sky reach.
    pub const INSIDE: u32 = 1 << 24;
    pub const GLOW_SHIFT: u32 = 25;
    /// Bare metal instead of paint.
    pub const METAL: u32 = 1 << 27;
    /// Only the front of it was made, and it should be seen from both sides.
    pub const THIN: u32 = 1 << 28;
}

/// How a face looks: its skin, its paint and how it answers light.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub skin: u32,
    pub tint: Rgb,
    /// 0 for lime wash and 1 for enamel.
    pub gloss: f64,
    pub metal: bool,
}

pub const fn paint(skin: u32, tint: Rgb) -> Paint {
    Paint { skin, tint, gloss: 0., metal: false }
}

impl Paint {
    pub const fn gloss(self, gloss: f64) -> Self {
        Self { gloss, ..self }
    }
    pub const fn metal(self, gloss: f64) -> Self {
        Self { gloss, metal: true, ..self }
    }
}

/// Which sides of a box are drawn: front, back, left (+X), right (-X), top, underside.
pub mod side {
    pub const F: u8 = 1;
    pub const B: u8 = 2;
    pub const L: u8 = 4;
    pub const R: u8 = 8;
    pub const T: u8 = 16;
    pub const U: u8 = 32;
    pub const WALLS: u8 = F | B | L | R;
    pub const OPEN: u8 = WALLS | T;
    pub const ALL: u8 = OPEN | U;
}
use side::*;

/// One quarter of a patch. A finer patch takes its place when somebody comes close.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quarter {
    /// Indices of faces without holes, and of those whose picture cuts holes.
    pub solid: Range<u32>,
    pub cut: Range<u32>,
    pub low: [f32; 3],
    pub high: [f32; 3],
}

/// Everything built on a patch as one mesh, measured from the corner of the patch.
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub mesh: Mesh,
    /// Quarters in order: x first, then z. The solid faces of all of them come before the cut ones.
    pub quarters: [Quarter; 4],
    /// Where the faces with holes begin.
    pub solid: u32,
}

/// Gathers quads for the buildings of one patch.
pub struct MeshMaker {
    pub mesh: Mesh,
    faces: [[Vec<u32>; 2]; 4],
    half: f64,
    /// Set for whatever is added next.
    pub inside: bool,
    pub glow: Glow,
    /// How freely the next corners move in the wind.
    pub loose: u8,
    pub thin: bool,
    origin: V3,
    hx: f64,
    hz: f64,
    seed: u8,
    quarter: usize,
}

impl MeshMaker {
    /// `size` is the side of the patch in metres.
    pub fn new(size: f64) -> Self {
        Self { mesh: Mesh::default(), faces: Default::default(), half: size / 2., inside: false, glow: Glow::None, loose: 0, thin: false, origin: [0.; 3], hx: 0., hz: 1., seed: 0, quarter: 0 }
    }

    /// Starts a building. (hx, hz) is where its front faces, which is its own +Z.
    pub fn begin(&mut self, x: f64, y: f64, z: f64, hx: f64, hz: f64, seed: u8) {
        (self.origin, self.hx, self.hz, self.seed) = ([x, y, z], hx, hz, seed);
        self.quarter = quarter_of(x, z, self.half);
    }

    pub fn seed(&self) -> u8 {
        self.seed
    }

    /// From the axes of the current building to those of the patch.
    pub fn place(&self, p: V3) -> [f32; 3] {
        let (hx, hz, o) = (self.hx, self.hz, self.origin);
        [(o[0] + p[0] * hz + p[2] * hx) as f32, (o[1] + p[1]) as f32, (o[2] - p[0] * hx + p[2] * hz) as f32]
    }

    pub fn heading(&self) -> (f64, f64) {
        (self.hx, self.hz)
    }

    /// Turns a direction of the current building to those of the patch.
    pub fn turn(&self, n: V3) -> V3 {
        [n[0] * self.hz + n[2] * self.hx, n[1], -n[0] * self.hx + n[2] * self.hz]
    }

    /// A corner of the current building. Returns its number.
    pub fn corner(&mut self, p: V3, n: V3, uv: [f64; 2], look: Paint, open: f64) -> u32 {
        let k = self.mesh.vertices.len() as u32;
        let mut normal = pack_normal(self.turn(n).map(|v| v as f32));
        normal[3] = (open.clamp(0., 1.) * 127.).round() as i8;
        let material = look.skin
            | (self.seed as u32) << material::SEED_SHIFT
            | ((look.gloss.clamp(0., 1.) * 255.).round() as u32) << material::GLOSS_SHIFT
            | (self.glow as u32) << material::GLOW_SHIFT
            | if self.inside { material::INSIDE } else { 0 }
            | if look.metal { material::METAL } else { 0 }
            | if self.thin { material::THIN } else { 0 };
        let [r, g, b] = look.tint;
        self.mesh.vertices.push(Vertex { position: self.place(p), normal, uv: uv.map(|v| v as f32), colour: [r, g, b, self.loose], material });
        k
    }

    /// Leaves out triangles without an area, which some shapes have at their tips.
    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        let v = &self.mesh.vertices;
        let [p, q, r] = [a, b, c].map(|k| v[k as usize].position);
        let [e, f] = [q, r].map(|s| [s[0] - p[0], s[1] - p[1], s[2] - p[2]]);
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        if n[0] * n[0] + n[1] * n[1] + n[2] * n[2] < 1e-11 {
            return;
        }
        let skin = v[a as usize].material & material::SKIN;
        self.faces[self.quarter][(CUT_FROM..=CUT_TO).contains(&skin) as usize].extend([a, b, c]);
    }

    /// Four corners, anticlockwise from outside: bottom left, bottom right, top right, top left. `at` is u and v of the
    /// bottom left, then of the top right. `open` is how much of the sky is seen from the lower and the upper edge.
    pub fn quad_open(&mut self, [a, b, c, d]: [V3; 4], at: [f64; 4], look: Paint, open: [f64; 2]) {
        let n = facing(a, b, d).or_else(|| facing(a, b, c)).or_else(|| facing(a, c, d));
        let Some(n) = n else { return };
        let [u0, v0, u1, v1] = at;
        let i = self.corner(a, n, [u0, v0], look, open[0]);
        self.corner(b, n, [u1, v0], look, open[0]);
        self.corner(c, n, [u1, v1], look, open[1]);
        self.corner(d, n, [u0, v1], look, open[1]);
        self.triangle(i, i + 1, i + 2);
        self.triangle(i, i + 2, i + 3);
    }

    pub fn quad(&mut self, corners: [V3; 4], at: [f64; 4], look: Paint) {
        self.quad_open(corners, at, look, [1., 1.]);
    }

    /// The same quad from both sides.
    pub fn quad_both(&mut self, [a, b, c, d]: [V3; 4], look: Paint) {
        self.quad([a, b, c, d], [0., 1., 1., 0.], look);
        self.quad([b, a, d, c], [0., 1., 1., 0.], look);
    }

    /// A box by its middle and full size, with its skin repeated every `per` metres.
    pub fn box_open(&mut self, [cx, cy, cz]: V3, [w, h, d]: V3, look: Paint, faces: u8, per: f64, open: [f64; 2]) {
        let [x0, x1, y0, y1, z0, z1] = [cx - w / 2., cx + w / 2., cy - h / 2., cy + h / 2., cz - d / 2., cz + d / 2.];
        let [su, sv, sd] = [w / per, h / per, d / per];
        if faces & F != 0 {
            self.quad_open([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0., sv, su, 0.], look, open);
        }
        if faces & B != 0 {
            self.quad_open([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [0., sv, su, 0.], look, open);
        }
        if faces & L != 0 {
            self.quad_open([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [0., sv, sd, 0.], look, open);
        }
        if faces & R != 0 {
            self.quad_open([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [0., sv, sd, 0.], look, open);
        }
        if faces & T != 0 {
            self.quad([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [0., sd, su, 0.], look);
        }
        if faces & U != 0 {
            self.quad_open([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0., sd, su, 0.], look, [0.45, 0.45]);
        }
    }

    pub fn cube(&mut self, middle: V3, size: V3, look: Paint, faces: u8) {
        self.box_open(middle, size, look, faces, 3., [1., 1.]);
    }

    /// A straight member between two points, `w` wide and `h` high across its length.
    pub fn beam(&mut self, a: V3, b: V3, w: f64, h: f64, look: Paint, ends: bool) {
        let d = sub(b, a);
        let long = length(d);
        if long < 1e-6 {
            return;
        }
        let d = scale(d, 1. / long);
        let side = if d[1].abs() > 0.999 { [1., 0., 0.] } else { unit(cross([0., 1., 0.], d)) };
        let up = cross(d, side);
        let at = |p: V3, s: f64, u: f64| add(p, add(scale(side, s * w / 2.), scale(up, u * h / 2.)));
        let ring = [[1., -1.], [1., 1.], [-1., 1.], [-1., -1.]];
        for k in 0..4 {
            let ([s0, u0], [s1, u1]) = (ring[k], ring[(k + 1) % 4]);
            let wide = if k % 2 == 0 { h } else { w };
            self.quad([at(b, s0, u0), at(a, s0, u0), at(a, s1, u1), at(b, s1, u1)], [0., wide / 3., long / 3., 0.], look);
        }
        if ends {
            self.quad([at(b, -1., -1.), at(b, 1., -1.), at(b, 1., 1.), at(b, -1., 1.)], [0., h / 3., w / 3., 0.], look);
            self.quad([at(a, 1., -1.), at(a, -1., -1.), at(a, -1., 1.), at(a, 1., 1.)], [0., h / 3., w / 3., 0.], look);
        }
    }

    /// A shape turned around an upright axis. `profile` lists radius and height from its foot to its top.
    pub fn lathe(&mut self, [cx, y0, cz]: V3, profile: &[[f64; 2]], sides: usize, look: Paint) {
        let around = profile.iter().fold(0_f64, |m, p| m.max(p[0]));
        let mut before = 0;
        let mut along = 0.;
        for (k, &[r, y]) in profile.iter().enumerate() {
            let (a, b) = (profile[k.saturating_sub(1)], profile[(k + 1).min(profile.len() - 1)]);
            let (dr, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dr.hypot(dy).max(1e-9);
            if k > 0 {
                along += (r - a[0]).hypot(y - a[1]);
            }
            let first = self.mesh.vertices.len() as u32;
            for s in 0..=sides {
                let (sn, cs) = (s as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
                let u = s as f64 / sides as f64 * (around * 2.).round().max(1.);
                self.corner([cx + sn * r, y0 + y, cz + cs * r], [sn * dy / l, -dr / l, cs * dy / l], [u, 8. - along / 3.], look, 0.9);
            }
            if k > 0 {
                for s in 0..sides as u32 {
                    self.triangle(before + s, before + s + 1, first + s + 1);
                    self.triangle(before + s, first + s + 1, first + s);
                }
            }
            before = first;
        }
    }

    /// An upright cylinder with a slightly raised top. `taper` is how wide its top is, as a share of its foot.
    pub fn drum(&mut self, [cx, y0, cz]: V3, r: f64, h: f64, sides: usize, look: Paint, taper: f64) {
        let first = self.mesh.vertices.len() as u32;
        let turns = (r * 2.1).round().max(1.);
        for s in 0..=sides {
            let (sn, cs) = (s as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
            let u = s as f64 / sides as f64 * turns;
            self.corner([cx + sn * r, y0, cz + cs * r], [sn, 0., cs], [u, h / 3.], look, 0.8);
            self.corner([cx + sn * r * taper, y0 + h, cz + cs * r * taper], [sn, 0., cs], [u, 0.], look, 1.);
        }
        for s in 0..sides as u32 {
            let (a, b) = (first + s * 2, first + s * 2 + 2);
            self.triangle(a, b, b + 1);
            self.triangle(a, b + 1, a + 1);
        }
        let rim = self.mesh.vertices.len() as u32;
        for s in 0..sides {
            let (sn, cs) = (s as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
            self.corner([cx + sn * r * taper, y0 + h, cz + cs * r * taper], [sn * 0.2, 1., cs * 0.2], [0.5 + sn * r / 3., 0.5 + cs * r / 3.], look, 1.);
        }
        let top = self.corner([cx, y0 + h + r * 0.12, cz], [0., 1., 0.], [0.5, 0.5], look, 1.);
        for s in 0..sides as u32 {
            self.triangle(rim + s, rim + (s + 1) % sides as u32, top);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.mesh.vertices.is_empty()
    }

    pub fn triangles(&self) -> usize {
        self.faces.iter().flatten().map(|f| f.len()).sum::<usize>() / 3
    }

    pub fn done(self) -> Built {
        let Self { mut mesh, faces, .. } = self;
        let mut quarters: [Quarter; 4] = Default::default();
        mesh.indices.reserve(faces.iter().flatten().map(Vec::len).sum());
        for cut in 0..2 {
            for (q, lists) in quarters.iter_mut().zip(&faces) {
                let from = mesh.indices.len() as u32;
                mesh.indices.extend_from_slice(&lists[cut]);
                *if cut == 0 { &mut q.solid } else { &mut q.cut } = from..mesh.indices.len() as u32;
            }
        }
        let solid = quarters[3].solid.end;
        for q in &mut quarters {
            (q.low, q.high) = bounds_of(&mesh, [q.solid.clone(), q.cut.clone()]);
        }
        Built { mesh, quarters, solid }
    }
}

/// Which quarter of a patch a place is in.
pub fn quarter_of(x: f64, z: f64, half: f64) -> usize {
    (x >= half) as usize + (z >= half) as usize * 2
}

fn bounds_of(mesh: &Mesh, ranges: [Range<u32>; 2]) -> ([f32; 3], [f32; 3]) {
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for i in ranges.into_iter().flatten() {
        let p = mesh.vertices[mesh.indices[i as usize] as usize].position;
        for a in 0..3 {
            low[a] = low[a].min(p[a]);
            high[a] = high[a].max(p[a]);
        }
    }
    if low[0] > high[0] { ([0.; 3], [0.; 3]) } else { (low, high) }
}

fn facing(a: V3, b: V3, d: V3) -> Option<V3> {
    let n = cross(sub(b, a), sub(d, a));
    let l = length(n);
    (l > 1e-9).then(|| scale(n, 1. / l))
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f64) -> V3 {
    a.map(|v| v * k)
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
pub fn unit(a: V3) -> V3 {
    scale(a, 1. / length(a).max(1e-12))
}
