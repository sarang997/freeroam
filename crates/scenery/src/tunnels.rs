//! The insides of tunnels and the stone around their mouths, each tunnel as one mesh.
//!
//! The hill above a tunnel is solid ground on every map of heights. Where it is still low above the road, a roof of
//! concrete carries it, and [`Mouth::behind`] says how far in the ground has to be cut away for the road to be seen.
use crate::mesh::{Mesh, Vertex};
use world::{tunnels_of, Land, OpenTunnel, RoadLine, ROAD_STEP, TUNNEL_HEIGHT};

/// What `Vertex::material` begins with. The shader knows these numbers too.
pub mod part {
    pub const LINING: u32 = 0;
    /// The road. Above the first four bits follow its kind, in four more, and half its width in centimetres.
    pub const FLOOR: u32 = 1;
    pub const STONE: u32 = 2;
    pub const BANDS: u32 = 3;
    pub const CONCRETE: u32 = 4;
    pub const LAMP: u32 = 5;
}

/// Metres that painted lines take to repeat.
const ALONG: f64 = 36.;
/// Metres between lamps.
pub const LAMPS: f64 = 12.;
/// Height at which the walls start to bend inward.
const SPRING: f64 = 3.1;
/// Metres of ground above the road that hide the roof altogether.
const BURIED: f64 = 7.6;
const THICK: f64 = 0.5;
const STEPS: usize = 12;
/// Metres that a vertex can be above the road, for its colour's fourth byte.
const TALL: f64 = 12.;
/// Metres to the nearer mouth that the first byte of a colour can tell.
const DEEP: f64 = 51.;

#[derive(Clone, Copy, Debug)]
pub struct Mouth {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The way out.
    pub hx: f64,
    pub hz: f64,
    /// Half the width of the opening.
    pub half: f64,
    /// Metres behind the portal up to which the ground cuts into the tunnel.
    pub behind: f64,
    /// How steeply the road rises on its way out.
    pub climb: f64,
    /// Metres to the other mouth.
    pub long: f64,
    /// How the tunnel bends there: metres to the left of the way out, for each square metre inward.
    pub curve: f64,
}

pub struct Tunnel {
    /// What the corners of the mesh are measured from.
    pub origin: [f64; 3],
    pub mesh: Mesh,
    pub mouths: [Mouth; 2],
    /// The middle of the road, every `ROAD_STEP` metres from one portal to the other.
    pub line: Vec<[f64; 3]>,
}

type V3 = [f64; 3];

/// The arch from its left foot to its right one, as metres aside and up.
fn arch(half: f64, tall: f64) -> Vec<[f64; 2]> {
    let mut out = vec![[half, 0.]];
    for k in 0..=STEPS {
        let (sin, cos) = (k as f64 / STEPS as f64 * std::f64::consts::PI).sin_cos();
        out.push([cos * half, SPRING + sin * (tall - SPRING)]);
    }
    out.push([-half, 0.]);
    out
}

struct Maker<'a> {
    land: &'a Land,
    line: &'a RoadLine,
    origin: V3,
    mesh: Mesh,
}

impl Maker<'_> {
    /// A place beside a sample of the road.
    fn at(&self, k: usize, [aside, up]: [f64; 2]) -> V3 {
        let r = self.line;
        [r.x[k] + f64::from(r.hz[k]) * aside, r.y[k] + up, r.z[k] - f64::from(r.hx[k]) * aside]
    }

    /// Metres that the ground lies above the road.
    fn cover(&self, k: usize, aside: f64) -> f64 {
        let [x, _, z] = self.at(k, [aside, 0.]);
        self.land.height_at(x, z, &[]) - self.line.y[k]
    }

    /// Four corners around a face, each with its place on the picture and its height above the road. The face looks away
    /// from `inner`.
    fn face(&mut self, corners: [(V3, [f64; 2], f64); 4], inner: V3, tint: [u8; 3], material: u32) {
        let [a, b, c, d] = corners.map(|c| c.0);
        let sub = |p: V3, q: V3| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let (e, f) = (sub(c, a), sub(d, b));
        let mut n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        if n.iter().map(|v| v * v).sum::<f64>() < 1e-10 {
            return;
        }
        let out = sub(a, inner);
        let backward = n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.;
        if backward {
            n = n.map(|v| -v);
        }
        let first = self.mesh.vertices.len() as u32;
        for (p, uv, up) in corners {
            let p = sub(p, self.origin).map(|v| v as f32);
            let up = (up.clamp(0., TALL) / TALL * 255.).round() as u8;
            self.mesh.vertices.push(Vertex::new(p, n.map(|v| v as f32), uv.map(|v| v as f32), [tint[0], tint[1], tint[2], up], material));
        }
        let turns = if backward { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] };
        self.mesh.indices.extend(turns.map(|i| first + i));
    }

    /// Lining, road and lamps between two samples. `s` is the place of the first along the road.
    fn bore(&mut self, k: usize, s: f64, deep: [f64; 2]) {
        let first = self.mesh.vertices.len();
        let halves = [k, k + 1].map(|k| f64::from(self.line.paved[k]) + 0.75);
        let rings = halves.map(|h| arch(h, TUNNEL_HEIGHT));
        // The lining looks inward, which is away from a place far outside of each piece.
        let far = |m: &Self, p: [f64; 2]| m.at(k, [p[0] * 9., 3. + (p[1] - 3.) * 9.]);
        for j in 0..rings[0].len() - 1 {
            let corner = |m: &Self, end: usize, j: usize| {
                let p = rings[end][j];
                (m.at(k + end, p), [s + end as f64 * ROAD_STEP, p[0]], p[1])
            };
            let four = [corner(self, 0, j), corner(self, 1, j), corner(self, 1, j + 1), corner(self, 0, j + 1)];
            let (p, q) = (rings[0][j], rings[0][j + 1]);
            let outside = far(self, [(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.]);
            self.face(four, outside, [255; 3], part::LINING);
        }
        let paved = f64::from(self.line.paved[k]);
        let floor = |m: &Self, end: usize, side: f64| (m.at(k + end, [halves[end] * side, 0.03]), [s + end as f64 * ROAD_STEP, halves[end] * side], 0.);
        let four = [floor(self, 0, 1.), floor(self, 1, 1.), floor(self, 1, -1.), floor(self, 0, -1.)];
        let below = self.at(k, [0., -9.]);
        self.face(four, below, [255; 3], part::FLOOR | (self.line.kind[k] as u32) << 4 | ((paved * 100.) as u32) << 8);
        if s % LAMPS == 0. {
            for side in [1., -1.] {
                // A slanted plate under the shoulder of the arch, long enough to be seen from afar.
                let half = halves[0];
                let [a, b] = [0.35, 0.95].map(|d| [side * (half - d), SPRING + (TUNNEL_HEIGHT - SPRING) * (1. - ((half - d) / half).powi(2)).sqrt() - 0.16]);
                let end = |m: &Self, p: [f64; 2], t: f64| {
                    let (u, v) = (m.at(k, p), m.at(k + 1, p));
                    ([u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t, u[2] + (v[2] - u[2]) * t], [0.; 2], p[1])
                };
                let four = [end(self, a, 0.), end(self, a, 0.36), end(self, b, 0.36), end(self, b, 0.)];
                let above = self.at(k, [side * halves[0], 9.]);
                self.face(four, above, [255; 3], part::LAMP);
            }
        }
        // Light depends on how far in a place is, which lies between the depths of the two samples.
        let run = f64::from(self.line.hx[k]).mul_add(self.line.x[k + 1] - self.line.x[k], f64::from(self.line.hz[k]) * (self.line.z[k + 1] - self.line.z[k]));
        for v in &mut self.mesh.vertices[first..] {
            let (x, z) = (f64::from(v.position[0]) + self.origin[0] - self.line.x[k], f64::from(v.position[2]) + self.origin[2] - self.line.z[k]);
            let on = ((x * f64::from(self.line.hx[k]) + z * f64::from(self.line.hz[k])) / run).clamp(0., 1.);
            v.colour[0] = ((deep[0] + (deep[1] - deep[0]) * on).min(DEEP) / DEEP * 255.).round() as u8;
        }
    }

    /// The roof from outside, with walls down to the ground on both sides.
    fn roof(&mut self, k: usize, feet: [[f64; 2]; 2], s: f64) {
        let rings = [k, k + 1].map(|k| arch(f64::from(self.line.paved[k]) + 0.75 + THICK, TUNNEL_HEIGHT + THICK));
        let last = rings[0].len() - 1;
        let place = |end: usize, j: usize| {
            let p = rings[end][j];
            if j == 0 { [p[0], feet[end][0]] } else if j == last { [p[0], feet[end][1]] } else { p }
        };
        let inner = self.at(k, [0., 2.]);
        let mut round = 0.;
        for j in 0..last {
            let (p, q) = (place(0, j), place(0, j + 1));
            let next = round + (p[0] - q[0]).hypot(p[1] - q[1]);
            let four = [(0, j, round), (1, j, round), (1, j + 1, next), (0, j + 1, next)].map(|(end, j, v)| {
                let p = place(end, j);
                (self.at(k + end, p), [s + end as f64 * ROAD_STEP, v], p[1])
            });
            self.face(four, inner, [255; 3], part::CONCRETE);
            round = next;
        }
    }

    /// The stone face around a mouth. `way` is 1 where the way out runs along the road.
    fn portal(&mut self, m: &Mouth) {
        let half = m.half;
        let (w, h) = (half + 3.4, TUNNEL_HEIGHT + 2.8);
        // Metres left of the way out, up, and out.
        let at = |p: V3| [m.x + m.hz * p[0] + m.hx * p[2], m.y + p[1], m.z - m.hx * p[0] + m.hz * p[2]];
        let ground = |land: &Land, x: f64, out: f64| {
            let p = at([x, 0., out]);
            land.height_at(p[0], p[2], &[]) - m.y
        };
        let foot = [1., -1.].map(|s| [half, w].map(|x| ground(self.land, x * s, 0.)).into_iter().fold(-1., f64::min) - 1.5);
        let ring = arch(half, TUNNEL_HEIGHT);
        let last = ring.len() - 1;
        let stone = |p: [f64; 2], z: f64| (at([p[0], p[1], z]), p, p[1]);
        // From the arch outward to the edge of the square.
        let outer = |j: usize| -> [f64; 2] {
            let [x, y] = ring[j];
            if j == 0 || j == last {
                return [w * x.signum(), y];
            }
            let up = y - SPRING;
            let f = (if x.abs() > 1e-3 { w / x.abs() } else { f64::INFINITY }).min(if up > 1e-3 { (h - SPRING) / up } else { f64::INFINITY });
            [x * f, SPRING + up * f]
        };
        for (z, inner) in [(0., -9.), (-0.9, 9.)] {
            let inner = at([0., 3., inner]);
            for j in 0..last {
                let (p, q, mut a, mut b) = (ring[j], ring[j + 1], outer(j), outer(j + 1));
                let (mut p, mut q) = (p, q);
                if j == 0 {
                    (p[1], a[1]) = (foot[0], foot[0]);
                } else if j + 1 == last {
                    (q[1], b[1]) = (foot[1], foot[1]);
                }
                self.face([stone(p, z), stone(q, z), stone(b, z), stone(a, z)], inner, [255; 3], part::STONE);
                // The corner of the square, between two rays that meet different edges of it.
                let on_side = |p: [f64; 2]| p[0].abs() > w - 1e-6;
                if j > 0 && j + 1 < last && on_side(a) != on_side(b) {
                    let corner = [w * (a[0] + b[0]).signum(), h];
                    self.face([stone(a, z), stone(b, z), stone(corner, z), stone(corner, z)], inner, [255; 3], part::STONE);
                }
            }
        }
        // A painted ring marks the edge of the opening, and the wall behind it is as thick as the roof is long.
        let mut round = 0.;
        for j in 0..last {
            let (p, q) = (ring[j], ring[j + 1]);
            let out = |r: [f64; 2]| {
                let (dx, dy) = (r[0], (r[1] - SPRING).max(0.));
                let l = dx.hypot(dy);
                [r[0] + dx / l * 0.55, r[1] + dy / l * 0.55]
            };
            let next = round + (p[0] - q[0]).hypot(p[1] - q[1]);
            let band = |p: [f64; 2], z: f64, u: f64, v: f64| (at([p[0], p[1], z]), [u, v], p[1]);
            let (a, b) = (out(p), out(q));
            self.face([band(p, 0.12, round, 0.), band(q, 0.12, next, 0.), band(b, 0.12, next, 0.55), band(a, 0.12, round, 0.55)], at([0., 3., -9.]), [255; 3], part::BANDS);
            self.face([band(a, 0.12, round, 0.5), band(b, 0.12, next, 0.5), band(b, 0., next, 0.6), band(a, 0., round, 0.6)], at([0., 3., 0.06]), [255; 3], part::BANDS);
            let far = [(p[0] + q[0]) * 5., 3. + ((p[1] + q[1]) / 2. - 3.) * 9.];
            self.face([band(p, 0.12, 0., round), band(q, 0.12, 0., next), band(q, 0., 0.12, next), band(p, 0., 0.12, round)], at([far[0], far[1], 0.06]), [255; 3], part::CONCRETE);
            round = next;
        }
        self.block(&at, [-w - 0.25, w + 0.25], [h - 0.02, h + 0.42], [-1.1, 0.35], part::CONCRETE);
        for (s, foot) in [(1., foot[0]), (-1., foot[1])] {
            // The ends of the wall, and wings that lean into the banks of the cutting.
            let end = at([0., 3., -0.4]);
            self.face([stone([s * w, foot], 0.), stone([s * w, foot], -0.9), stone([s * w, h], -0.9), stone([s * w, h], 0.)], end, [225; 3], part::STONE);
            let low = (ground(self.land, s * (w + 5.), 3.6) - 1.5).min(foot);
            let wing = |x: f64, y: f64, z: f64| (at([s * x, y, z]), [s * x, y], y);
            for back in [0., -0.7] {
                let inner = at([0., 3., if back == 0. { -30. } else { 30. }]);
                self.face([wing(w, low, back), wing(w + 5., low, 3.6 + back), wing(w + 5., 2.4, 3.6 + back), wing(w, h - 1.2, back)], inner, [255; 3], part::STONE);
            }
            self.face([wing(w, h - 1.2, 0.), wing(w + 5., 2.4, 3.6), wing(w + 5., 2.4, 2.9), wing(w, h - 1.2, -0.7)], at([s * w, -20., 0.]), [255; 3], part::CONCRETE);
            self.face([wing(w + 5., low, 3.6), wing(w + 5., low, 2.9), wing(w + 5., 2.4, 2.9), wing(w + 5., 2.4, 3.6)], end, [255; 3], part::STONE);
        }
    }

    fn block(&mut self, at: &impl Fn(V3) -> V3, x: [f64; 2], y: [f64; 2], z: [f64; 2], material: u32) {
        let middle = at([(x[0] + x[1]) / 2., (y[0] + y[1]) / 2., (z[0] + z[1]) / 2.]);
        for axis in 0..3 {
            for side in 0..2 {
                let four = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| {
                    let pick = [[side, i, j], [i, side, j], [i, j, side]][axis];
                    let p = [x[pick[0]], y[pick[1]], z[pick[2]]];
                    (at(p), if axis == 0 { [p[2], p[1]] } else { [p[0], p[3 - axis]] }, p[1])
                });
                self.face(four, middle, [255; 3], material);
            }
        }
    }
}

fn build(land: &Land, t: &OpenTunnel) -> Option<Tunnel> {
    let r = &land.roads[t.road];
    let (a, b) = (t.from.checked_sub(1)?, t.to + 1);
    if b >= r.count {
        return None;
    }
    let mut m = Maker { land, line: r, origin: [r.x[a], r.y[a], r.z[a]], mesh: Mesh::default() };
    // The lowest ground over the width of the tunnel, and beside its walls.
    let ground: Vec<[f64; 3]> = (a..=b)
        .map(|k| {
            let half = f64::from(r.paved[k]) + 0.75 + THICK;
            [half, 0., -half].map(|x| m.cover(k, x))
        })
        .collect();
    let bare = |k: usize| ground[k - a].iter().any(|c| *c < BURIED);
    let start = (a as f64 * ROAD_STEP) % ALONG;
    for k in a..b {
        let s = start + (k - a) as f64 * ROAD_STEP;
        m.bore(k, s, [k, k + 1].map(|k| (k - a).min(b - k) as f64 * ROAD_STEP));
        if bare(k) || bare(k + 1) {
            let feet = [k, k + 1].map(|k| [ground[k - a][0], ground[k - a][2]].map(|c| c.min(0.) - 1.5));
            m.roof(k, feet, s);
        }
    }
    let long = (r.x[a] - r.x[b]).hypot(r.z[a] - r.z[b]);
    let mouths = [(a, 1isize), (b, -1)].map(|(k, inward)| {
        let on = k.saturating_add_signed(inward);
        let (dx, dz) = (r.x[k] - r.x[on], r.z[k] - r.z[on]);
        let l = dx.hypot(dz);
        let (hx, hz) = (dx / l, dz / l);
        // Bare ground in the other half belongs to the other mouth.
        let most = (b - a) / 2 + 1;
        let deep = (0..=most).rev().find(|n| bare(k.saturating_add_signed(inward * *n as isize))).unwrap_or(0) + 2;
        let q = k.saturating_add_signed(inward * deep.min(b - a) as isize);
        let (px, pz) = (r.x[q] - r.x[k], r.z[q] - r.z[k]);
        let along = px * hx + pz * hz;
        Mouth { x: r.x[k], y: r.y[k], z: r.z[k], hx, hz, half: f64::from(r.paved[k]) + 0.75, behind: (deep as f64 * ROAD_STEP).min(long), long, climb: (r.y[q] - r.y[k]) / along, curve: (px * hz - pz * hx) / (along * along) }
    });
    mouths.iter().for_each(|mouth| m.portal(mouth));
    Some(Tunnel { origin: m.origin, mesh: m.mesh, mouths, line: (a..=b).map(|k| [r.x[k], r.y[k], r.z[k]]).collect() })
}

/// Every tunnel of the land that has two mouths.
pub fn tunnels(land: &Land) -> Vec<Tunnel> {
    tunnels_of(&land.roads).iter().filter_map(|t| build(land, t)).collect()
}
