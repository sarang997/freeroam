//! Dhabas, tea stalls and the like, built from their layouts in `world`. They use the walls, tins, boards and units of the
//! houses, so that they cost no material of their own and look as if the same people had made them.
use super::houses::{Finish, Ground};
use super::kit::{Piece, Unit};
use super::mesh::{paint, side::*, Glow, MeshMaker, Paint, Rgb, V3};
use super::skins::{board_at, Skin};
use world::{hash2, Establishment, EstablishmentKind, Furnishing, Furniture};

const WHITE: Rgb = [255; 3];
const STEEL: Paint = paint(Skin::METAL, [150, 152, 152]).gloss(0.5);
const POT: Paint = paint(Skin::METAL, [196, 194, 188]).metal(0.4);
const SOOT: Paint = paint(Skin::METAL, [44, 41, 38]);
const POLE: Paint = paint(Skin::METAL, [104, 108, 106]).gloss(0.2);
const OLD_WOOD: Paint = paint(Skin::PLANKS, [150, 122, 92]);

/// Builds a place. `corner` is the corner of its patch, and `number` tells it apart from the houses there.
pub fn build(e: &Establishment, corner: [f64; 2], number: u8, finish: Finish, ground: Ground, m: &mut MeshMaker, pieces: &mut Vec<Piece>) {
    m.begin(e.x - corner[0], e.y, e.z - corner[1], e.hx, e.hz, number);
    m.loose = 0;
    let mut w = Inn { e, m, pieces, ground, near: finish == Finish::Near };
    match e.kind {
        EstablishmentKind::ChaiStall => w.shack(),
        EstablishmentKind::Dhaba => w.dhaba(),
        EstablishmentKind::Restaurant => w.hall(),
        EstablishmentKind::Riverside => w.riverside(),
    }
    w.forecourt();
    for f in &e.furniture {
        w.furnish(f);
    }
}

struct Inn<'a> {
    e: &'a Establishment,
    m: &'a mut MeshMaker,
    pieces: &'a mut Vec<Piece>,
    ground: Ground<'a>,
    near: bool,
}

/// How a roof of tin lies: over which part of the plot, how high at its back and front, and its paint.
struct Sheet {
    u: [f64; 2],
    v: [f64; 2],
    y: [f64; 2],
    look: Paint,
}

mod parking;
impl Inn<'_> {
    fn luck(&self, n: i32) -> f64 {
        hash2(self.e.seed, n, 1203)
    }

    fn floor(&self) -> f64 {
        self.e.floor
    }

    /// A box by its sides.
    fn block(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], look: Paint, faces: u8) {
        self.m.cube([(x[0] + x[1]) / 2., (y[0] + y[1]) / 2., (z[0] + z[1]) / 2.], [x[1] - x[0], y[1] - y[0], z[1] - z[0]], look, faces);
    }

    fn unit(&mut self, unit: Unit, at: V3, turn: f64, stretch: [f64; 2], tint: Rgb) {
        if self.near {
            let (sn, cs) = turn.sin_cos();
            let to = self.m.turn([sn, 0., cs]);
            self.pieces.push(Piece::new(unit, self.m.place(at), (to[0], to[2]), stretch, 0., tint, 255));
        }
    }

    /// A mono-pitch roof of corrugated tin on its rafters, seen from both sides.
    fn tin(&mut self, s: &Sheet) {
        let (long, deep) = (s.u[1] - s.u[0], s.v[1] - s.v[0]);
        let [a, b, c, d] = [[s.u[0], s.y[1], s.v[1]], [s.u[1], s.y[1], s.v[1]], [s.u[1], s.y[0], s.v[0]], [s.u[0], s.y[0], s.v[0]]];
        self.m.quad([a, b, c, d], [0., deep / 3., long / 3., 0.], s.look);
        let low = |p: V3| [p[0], p[1] - 0.05, p[2]];
        self.m.quad_open([low(d), low(c), low(b), low(a)], [0., 0., long / 3., deep / 3.], s.look, [0.25, 0.55]);
        // Its edges, which show that the sheet has a thickness.
        self.m.quad([low(a), low(b), b, a], [0., 0.02, long / 3., 0.], s.look);
        self.m.quad([low(b), low(c), c, b], [0., 0.02, deep / 3., 0.], s.look);
        self.m.quad([low(d), low(a), a, d], [0., 0.02, deep / 3., 0.], s.look);
        self.m.quad([low(c), low(d), d, c], [0., 0.02, long / 3., 0.], s.look);
        if self.near {
            let n = (long / 1.4).round() as usize;
            for k in 0..=n {
                let u = s.u[0] + 0.12 + (long - 0.24) * k as f64 / n as f64;
                self.m.beam([u, s.y[0] - 0.12, s.v[0] + 0.05], [u, s.y[1] - 0.12, s.v[1] - 0.05], 0.06, 0.11, OLD_WOOD, true);
            }
            self.m.beam([s.u[0], s.y[1] - 0.2, s.v[1] - 0.18], [s.u[1], s.y[1] - 0.2, s.v[1] - 0.18], 0.1, 0.12, OLD_WOOD, true);
        }
    }

    /// Posts from the ground to a height, along a line in front.
    fn posts(&mut self, u: &[f64], v: f64, top: f64, thick: f64, look: Paint) {
        for &u in u {
            let foot = self.e.stand(u, v) - 0.25;
            self.block([u - thick / 2., u + thick / 2.], [foot, top], [v - thick / 2., v + thick / 2.], look, WALLS);
        }
    }

    /// A painted board that leans forward a little.
    fn board(&mut self, n: usize, [u0, u1]: [f64; 2], y0: f64, v: f64, lit: bool) {
        let (skin, row) = board_at(n);
        let y1 = y0 + (u1 - u0) * 0.25;
        self.m.glow = if lit { Glow::Dusk } else { Glow::None };
        self.m.quad([[u0, y0, v], [u1, y0, v], [u1, y1, v + 0.1], [u0, y1, v + 0.1]], [0.004, row + 0.246, 0.996, row + 0.004], paint(skin, WHITE).gloss(0.3));
        self.m.glow = Glow::None;
        self.m.quad([[u1, y0, v - 0.05], [u0, y0, v - 0.05], [u0, y1, v + 0.05], [u1, y1, v + 0.05]], [0., 0.2, (u1 - u0) / 3., 0.], STEEL);
        for (a, b) in [([u0, y0], [u0, y1]), ([u1, y0], [u1, y1])] {
            self.m.beam([a[0], a[1], v - 0.02], [b[0], b[1], v + 0.08], 0.05, 0.08, STEEL, true);
        }
        self.m.beam([u0, y1, v + 0.08], [u1, y1, v + 0.08], 0.08, 0.05, STEEL, true);
        self.m.beam([u0, y0, v - 0.02], [u1, y0, v - 0.02], 0.08, 0.05, STEEL, true);
    }

    /// Cloth that slopes down from a wall or a rope, with a hem.
    fn awning(&mut self, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2], [y0, y1]: [f64; 2], look: Paint) {
        let (long, deep) = (u1 - u0, v1 - v0);
        // It sags between its ropes.
        let n = if self.near { 4 } else { 1 };
        self.m.loose = 40;
        for k in 0..n {
            let (a, b) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            let at = |t: f64| (v0 + deep * t, y0 + (y1 - y0) * t - 0.13 * (t * std::f64::consts::PI).sin() * f64::from(n > 1));
            let ((va, ya), (vb, yb)) = (at(a), at(b));
            let q = [[u0, yb, vb], [u1, yb, vb], [u1, ya, va], [u0, ya, va]];
            self.m.quad(q, [0., b * deep / 3., long / 3., a * deep / 3.], look);
            let low = q.map(|p| [p[0], p[1] - 0.015, p[2]]);
            self.m.quad_open([low[3], low[2], low[1], low[0]], [0., a * deep / 3., long / 3., b * deep / 3.], look, [0.5, 0.7]);
        }
        let hem = [[u0, y1 - 0.22, v1 + 0.01], [u1, y1 - 0.22, v1 + 0.01], [u1, y1, v1], [u0, y1, v1]];
        self.m.loose = 90;
        self.m.quad(hem, [0., 0.07, long / 3., 0.], look);
        self.m.quad([hem[1], hem[0], hem[3], hem[2]], [0., 0.07, long / 3., 0.], look);
        self.m.loose = 0;
    }

    /// The shell of a building that is open in front: plinth, floor, back and sides, and a lit room.
    fn room(&mut self, top: f64, wall: Paint, inside: Rgb, low: Option<(f64, Paint)>) {
        let [[u0, u1], [v0, v1]] = self.e.house;
        let floor = self.floor();
        let t = 0.16;
        // Down to wherever the ground is.
        let foot = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]].into_iter().map(|[u, v]| self.under(u, v)).fold(0., f64::min) - 0.4;
        self.block([u0 - 0.06, u1 + 0.06], [foot, floor], [v0 - 0.06, v1 + 0.28], paint(Skin::RUBBLE, [196, 188, 176]), OPEN);
        for (x, z) in [([u0, u1], [v0, v0 + t]), ([u0, u0 + t], [v0 + t, v1]), ([u1 - t, u1], [v0 + t, v1])] {
            self.block(x, [floor, top], z, wall, OPEN);
            if let Some((high, look)) = low {
                // A band of darker paint, where shoulders and wet mops go.
                let g = 0.012;
                self.block([x[0] - g, x[1] + g], [floor, floor + high], [z[0] - g, z[1] + g], look, WALLS);
            }
        }
        // What the eye sees through the open front, lit by its own lamps after dusk.
        self.m.glow = Glow::Room;
        let look = paint(Skin::PLASTER, inside);
        let (a, b, c) = (u0 + t + 0.01, u1 - t - 0.01, v0 + t + 0.01);
        let (w, h, d) = ((b - a) / 3., (top - floor) / 3., (v1 - c) / 3.);
        self.m.quad_open([[a, floor, c], [b, floor, c], [b, top, c], [a, top, c]], [0., h, w, 0.], look, [0.5, 0.4]);
        self.m.quad_open([[a, floor, v1], [a, floor, c], [a, top, c], [a, top, v1]], [0., h, d, 0.], look, [0.6, 0.5]);
        self.m.quad_open([[b, floor, c], [b, floor, v1], [b, top, v1], [b, top, c]], [0., h, d, 0.], look, [0.5, 0.6]);
        self.m.quad_open([[a, floor + 0.012, v1], [b, floor + 0.012, v1], [b, floor + 0.012, c], [a, floor + 0.012, c]], [0., d, w, 0.], paint(Skin::CONCRETE, [176, 160, 142]).gloss(0.25), [0.7, 0.45]);
        self.m.quad_open([[a, top - 0.02, c], [b, top - 0.02, c], [b, top - 0.02, v1], [a, top - 0.02, v1]], [0., 0., w, d], look, [0.35, 0.5]);
        self.m.glow = Glow::None;
    }

    /// Height of the ground at a place of the layout, above that of the plot.
    fn under(&self, u: f64, v: f64) -> f64 {
        let p = self.e.world(u, 0., v);
        (self.ground)(p.x, p.z) - self.e.y
    }

    /// Shelves of packets and bottles at the back of a room.
    fn shelves(&mut self, [u0, u1]: [f64; 2], rows: &[f64]) {
        let v = self.e.house[1][0] + 0.2;
        let floor = self.floor();
        self.m.glow = Glow::Room;
        for (k, &y) in rows.iter().enumerate() {
            let y = floor + y;
            self.block([u0, u1], [y - 0.03, y], [v, v + 0.3], OLD_WOOD, F | T | U);
            let shift = k as f64 * 0.37;
            self.m.quad([[u0 + 0.04, y, v + 0.24], [u1 - 0.04, y, v + 0.24], [u1 - 0.04, y + 0.3, v + 0.24], [u0 + 0.04, y + 0.3, v + 0.24]], [shift, 0.1, shift + (u1 - u0) / 3., 0.], paint(Skin::GOODS, WHITE).gloss(0.3));
        }
        self.m.glow = Glow::None;
    }

    /// The counter that a stove stands on, tiled in front.
    fn counter(&mut self, [u0, u1]: [f64; 2], v: f64, look: Paint) {
        let floor = self.floor();
        self.block([u0, u1], [floor, floor + 0.82], [v, v + 0.55], look, WALLS);
        self.block([u0 - 0.05, u1 + 0.05], [floor + 0.82, floor + 0.86], [v - 0.04, v + 0.6], STEEL, ALL);
    }

    /// Bulbs on a wire between two poles.
    fn bulbs(&mut self, a: V3, b: V3, n: usize) {
        let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t - 0.35 * (t * std::f64::consts::PI).sin(), a[2] + (b[2] - a[2]) * t];
        let steps = if self.near { n } else { n / 2 };
        let hue: [Rgb; 3] = [[255, 214, 140], [255, 190, 110], [255, 226, 170]];
        for k in 0..steps {
            let (p, q) = (at(k as f64 / steps as f64), at((k + 1) as f64 / steps as f64));
            if self.near {
                self.m.beam(p, q, 0.014, 0.014, SOOT, false);
            }
            self.m.glow = Glow::Dusk;
            self.m.cube([q[0], q[1] - 0.06, q[2]], [0.06, 0.08, 0.06], paint(Skin::METAL, hue[k % 3]), ALL);
            self.m.glow = Glow::None;
        }
    }

    /// Prayer flags between two places, that never hang still.
    fn flags(&mut self, a: V3, b: V3) {
        let long = (b[0] - a[0]).hypot(b[2] - a[2]);
        let n = if self.near { (long / 1.2) as usize } else { 2 };
        let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t - 0.5 * (t * std::f64::consts::PI).sin(), a[2] + (b[2] - a[2]) * t];
        for k in 0..n {
            let (p, q) = (at(k as f64 / n as f64), at((k + 1) as f64 / n as f64));
            let low = |p: V3| [p[0], p[1] - 0.3, p[2]];
            let u = k as f64 * long / n as f64 / 3.;
            self.m.loose = 150;
            let uv = [u, 1., u + long / n as f64 / 3., 0.];
            self.m.quad([low(p), low(q), q, p], uv, paint(Skin::FLAGS, WHITE));
            self.m.quad([low(q), low(p), p, q], uv, paint(Skin::FLAGS, WHITE));
            self.m.loose = 0;
        }
    }

    fn chimney(&mut self) {
        let [u, y, v] = self.e.chimney;
        self.m.drum([u, y - 1.1, v], 0.09, 1.02, 8, SOOT, 1.);
        self.m.lathe([u, y - 0.1, v], &[[0.05, 0.06], [0.17, 0.06], [0.02, 0.16]], 8, SOOT);
    }

    // --- The four kinds ---------------------------------------------------------------------------------------------

    /// Planks, tin and a blue sheet, leaning on the hill.
    fn shack(&mut self) {
        let [[u0, u1], [v0, v1]] = self.e.house;
        let floor = self.floor();
        let top = floor + 2.35;
        self.room(top, paint(Skin::PLANKS, [122, 150, 156]), [168, 176, 158], None);
        self.counter([u0 + 0.2, u1 - 0.05], v1 - 0.55, paint(Skin::PLANKS, [160, 128, 92]));
        self.shelves([u0 + 0.25, u1 - 0.25], &[1.15, 1.6]);
        let rust = paint(Skin::TIN, [152, 128, 112]);
        self.tin(&Sheet { u: [u0 - 0.35, u1 + 0.35], v: [v0 - 0.25, v1 + 0.45], y: [top + 0.12, top + 0.42], look: rust });
        // Stones hold the sheets down when the wind comes up the valley.
        for (k, u) in [-1.5, -0.4, 0.9, 1.7].into_iter().enumerate() {
            let v = v0 + 0.35 + 0.5 * (k % 3) as f64;
            let y = top + 0.12 + (v - v0 + 0.25) / (v1 - v0 + 0.7) * 0.3;
            self.m.lathe([u, y - 0.02, v], &[[0.13, 0.], [0.15, 0.07], [0.02, 0.15]], 6, paint(Skin::RUBBLE, [170, 164, 156]));
        }
        let porch = v1 + self.e.porch;
        self.awning([u0 - 0.2, u1 + 0.2], [v1 + 0.3, porch], [floor + 2.3, floor + 2.02], paint(Skin::CLOTH, [52, 98, 168]));
        self.posts(&[u0 - 0.1, u1 + 0.1], porch - 0.06, floor + 2.06, 0.07, paint(Skin::PLANKS, [128, 102, 76]));
        self.board(self.e.board, [-1.5, 1.5], floor + 2.42, v1 + 0.52, true);
        self.board(27, [u1 + 0.02 + 0.25, u1 + 1.85], self.under(u1 + 1., v1) + 1.35, v1 - 0.15, false);
        self.posts(&[u1 + 0.35, u1 + 1.75], v1 - 0.2, floor + 1.4, 0.06, OLD_WOOD);
        // Packets of crisps hang in rows from the beam.
        if self.near {
            for (k, u) in [-1.35, -1.12, 1.02, 1.25, 1.48].into_iter().enumerate() {
                let tint: Rgb = [[196, 60, 44], [214, 170, 50], [60, 120, 70], [70, 96, 160], [206, 110, 40]][k];
                self.m.loose = 60;
                self.m.quad_both([[u - 0.09, floor + 1.45, v1 + 0.08], [u + 0.09, floor + 1.45, v1 + 0.08], [u + 0.09, floor + 2.1, v1 + 0.05], [u - 0.09, floor + 2.1, v1 + 0.05]], paint(Skin::CLOTH, tint).gloss(0.5));
                self.m.loose = 0;
            }
        }
        self.chimney();
        self.flags([u0 - 0.3, top + 0.4, v1], [-7.2, self.e.stand(-7.2, 0.) + 2.4, -1.6]);
        self.posts(&[-7.2], -1.6, self.e.stand(-7.2, 0.) + 2.5, 0.07, OLD_WOOD);
    }

    /// Lime wash above, blue below, a veranda on wooden posts and a tandoor in the corner.
    fn dhaba(&mut self) {
        let [[u0, u1], [v0, v1]] = self.e.house;
        let floor = self.floor();
        let top = floor + 2.75;
        self.room(top, paint(Skin::PLASTER, [232, 214, 170]), [120, 168, 172], Some((1.05, paint(Skin::PLASTER, [70, 122, 140]))));
        // The kitchen on the left hand, a wall with a hatch, and the dining room.
        let wall = paint(Skin::PLASTER, [120, 168, 172]);
        self.block([1.3, 1.44], [floor, top], [v0 + 0.16, v1], wall, WALLS);
        self.counter([1.5, 3.05], v1 - 0.75, paint(Skin::CONCRETE, [214, 206, 192]));
        self.block([u1 - 0.75, u1], [floor, floor + 0.8], [v1 - 0.75, v1 - 0.1], paint(Skin::MUD, [186, 140, 104]), OPEN);
        self.shelves([1.7, u1 - 0.4], &[1.1, 1.55, 2.0]);
        // Pillars of the front.
        for u in [u0 + 0.12, -1.9, 1.37, u1 - 0.12] {
            self.block([u - 0.14, u + 0.14], [floor, top], [v1 - 0.28, v1], paint(Skin::PLASTER, [214, 92, 66]), WALLS);
        }
        self.block([u0, u1], [top - 0.35, top], [v1 - 0.2, v1 + 0.02], paint(Skin::PLASTER, [232, 214, 170]), F | B | U);
        // Red tin over the house, older tin over the veranda.
        let ridge = top + 1.0;
        let middle = (v0 + v1) / 2.;
        let red = paint(Skin::TIN, [158, 62, 48]).gloss(0.25);
        self.tin(&Sheet { u: [u0 - 0.4, u1 + 0.4], v: [middle, v1 + 0.45], y: [ridge, top + 0.1], look: red });
        self.back_slope([u0 - 0.4, u1 + 0.4], [v0 - 0.45, middle], [top + 0.1, ridge], red);
        self.gables([v0, v1], [top, ridge], [u0, u1], paint(Skin::PLANKS, [142, 116, 88]));
        let porch = v1 + self.e.porch;
        self.tin(&Sheet { u: [u0 - 0.2, 1.7], v: [v1 + 0.02, porch], y: [top - 0.12, floor + 2.22], look: paint(Skin::TIN, [128, 134, 132]) });
        self.posts(&[u0 - 0.05, -3.2, -1.3, 0.9], porch - 0.18, floor + 2.18, 0.12, paint(Skin::PLANKS, [96, 130, 120]));
        self.awning([1.75, u1 + 0.5], [v1 + 0.05, v1 + 2.0], [floor + 2.35, floor + 2.05], paint(Skin::AWNING, [200, 84, 54]));
        self.posts(&[u1 + 0.45], v1 + 1.95, floor + 2.08, 0.06, POLE);
        // The name along the edge of the roof, and what there is to eat beside the way in.
        self.board(self.e.board, [-4.3, 0.1], floor + 2.28, porch + 0.02, true);
        self.board(26, [2.1, 4.9], floor + 2.42, v1 + 0.24, true);
        self.standing_board(27, -14.0, 1.1, 2.2);
        self.unit(Unit::Tank, [-3.2, ridge - 0.55, middle + 0.2], 0., [1., 1.], [40, 42, 44]);
        self.unit(Unit::Dish, [4.4, ridge - 0.25, middle + 0.5], 0.6, [1., 1.], WHITE);
        self.unit(Unit::Tube, [-3.4, floor + 2.5, v0 + 0.22], 0., [1., 1.], WHITE);
        self.unit(Unit::Tube, [3.3, floor + 2.5, v0 + 0.22], 0., [1., 1.], WHITE);
        self.unit(Unit::Pot, [u0 - 0.35, self.e.stand(u0 - 0.35, 0.), v1 + 0.3], 0., [1.3, 1.3], [176, 92, 62]);
        self.unit(Unit::Pot, [1.62, self.e.stand(1.6, 1.), porch - 0.3], 0., [1.1, 1.1], [196, 190, 176]);
        self.chimney();
    }

    /// A long concrete hall with a parapet for its name, painted by a paint company.
    fn hall(&mut self) {
        let [[u0, u1], [v0, v1]] = self.e.house;
        let floor = self.floor();
        let top = floor + 3.1;
        self.room(top, paint(Skin::PLASTER, [236, 224, 200]), [226, 204, 158], Some((0.95, paint(Skin::PLASTER, [158, 58, 46]))));
        let wall = paint(Skin::PLASTER, [236, 224, 200]);
        self.block([2.95, 3.1], [floor, top], [v0 + 0.16, v1], paint(Skin::PLASTER, [226, 204, 158]), WALLS);
        self.counter([3.3, 6.0], v1 - 0.75, paint(Skin::CONCRETE, [224, 220, 212]).gloss(0.4));
        self.block([6.15, 7.3], [floor, floor + 0.8], [v1 - 0.75, v1 - 0.1], paint(Skin::BRICK, [176, 110, 86]), OPEN);
        self.shelves([3.4, u1 - 0.4], &[1.1, 1.55, 2.0]);
        self.shelves([-8.2, -6.6], &[1.2, 1.65, 2.1]);
        for k in 0..6 {
            let u = u0 + 0.16 + (u1 - u0 - 0.32) * [0., 0.2, 0.385, 0.565, 0.675, 1.][k];
            self.block([u - 0.16, u + 0.16], [floor, top], [v1 - 0.32, v1], paint(Skin::PLASTER, [158, 58, 46]), WALLS);
        }
        // Flat roof, parapet and the bars that wait for another floor.
        self.block([u0 - 0.15, u1 + 0.15], [top, top + 0.2], [v0 - 0.15, v1 + 0.15], paint(Skin::CONCRETE, [206, 200, 190]), ALL);
        let rim = top + 1.0;
        self.block([u0, u1], [top + 0.2, rim], [v1 - 0.12, v1], wall, ALL);
        for u in [[u0, u0 + 0.12], [u1 - 0.12, u1]] {
            self.block(u, [top + 0.2, top + 0.75], [v0, v1 - 0.12], wall, OPEN);
        }
        self.block([u0, u1], [top + 0.2, top + 0.75], [v0, v0 + 0.12], wall, OPEN);
        if self.near {
            for u in [u0 + 0.2, u0 + 3.0, u1 - 3.0, u1 - 0.2] {
                for (a, b) in [(-0.07, -0.05), (0.07, 0.06), (0.0, -0.1)] {
                    self.m.beam([u + a, top + 0.2, v0 + 0.3 + b], [u + a * 1.4, top + 1.3 + a * 2., v0 + 0.3 + b * 1.6], 0.018, 0.018, paint(Skin::METAL, [112, 74, 52]), false);
                }
            }
        }
        let porch = v1 + self.e.porch;
        for (k, u) in [u0, -4.55, -0.5, 3.0].into_iter().enumerate() {
            let next = [-4.6, -0.55, 2.95, u1][k];
            let tint: Rgb = [[176, 58, 48], [214, 158, 62], [62, 112, 84], [176, 58, 48]][k];
            self.awning([u + 0.03, next - 0.03], [v1 + 0.05, porch], [floor + 2.6, floor + 2.28], paint(Skin::AWNING, tint));
        }
        self.posts(&[u0 + 0.05, -4.58, -0.52, 2.98, u1 - 0.05], porch - 0.05, floor + 2.32, 0.07, POLE);
        self.board(self.e.board, [-7.6, -0.2], top + 0.42, v1 + 0.04, true);
        self.board(3, [0.4, 4.4], top + 0.5, v1 + 0.04, true);
        self.board(26, [4.8, 8.4], top + 0.3, v1 + 0.04, true);
        self.standing_board(self.e.board, 20.3, 0.65, 3.4);
        self.unit(Unit::Tank, [-6.8, top + 0.2, v0 + 1.2], 0., [1.1, 1.1], [40, 42, 44]);
        self.unit(Unit::Tank, [-5.2, top + 0.2, v0 + 1.1], 0., [1.1, 1.1], [40, 42, 44]);
        self.unit(Unit::Dish, [2.2, top + 0.2, v0 + 1.4], 0.5, [1., 1.], WHITE);
        for u in [-6.6, -3.2, 0.4, 5.4] {
            self.unit(Unit::Tube, [u, floor + 2.8, v0 + 0.22], 0., [1., 1.], WHITE);
        }
        for u in [u0 - 0.4, u1 + 0.4] {
            self.unit(Unit::Pot, [u, self.e.stand(u, 1.), v1 + 1.4], 0., [1.5, 1.6], [176, 92, 62]);
        }
        self.chimney();
    }

    /// A kitchen of river stone and cedar, and a deck on posts above the water with bulbs strung over it.
    fn riverside(&mut self) {
        let [[u0, u1], [v0, v1]] = self.e.house;
        let floor = self.floor();
        let top = floor + 2.55;
        self.room(top, paint(Skin::STONE, [200, 194, 184]), [206, 176, 128], None);
        self.counter([-0.2, 2.6], v1 - 0.7, paint(Skin::SLATS, [168, 122, 80]));
        self.shelves([-0.3, 3.2], &[1.1, 1.55]);
        self.block([-0.75, -0.6], [floor, top], [v0 + 0.16, v1], paint(Skin::PLANKS, [156, 116, 78]), WALLS);
        let cedar = paint(Skin::PLANKS, [142, 100, 66]);
        for u in [u0 + 0.1, -0.68, u1 - 0.1] {
            self.block([u - 0.1, u + 0.1], [floor, top], [v1 - 0.2, v1], cedar, WALLS);
        }
        let green = paint(Skin::TIN, [58, 96, 82]).gloss(0.3);
        self.tin(&Sheet { u: [u0 - 0.45, u1 + 0.45], v: [v0 - 0.35, v1 + self.e.porch], y: [top + 0.75, top + 0.02], look: green });
        for u in [u0, u1 - 0.1] {
            // The triangle between the side wall and the slope of the roof.
            let deep = v1 - v0;
            let high = |v: f64| top + 0.72 - 0.73 * (v - v0 + 0.35) / (deep + 0.35 + self.e.porch);
            let q = [[u, top, v0], [u, top, v1], [u, high(v1), v1], [u, high(v0), v0]];
            self.m.quad_both(q, cedar);
            let q = q.map(|p| [p[0] + 0.1, p[1], p[2]]);
            self.m.quad_both(q, cedar);
        }
        let back = [[u1, top, v0], [u0, top, v0], [u0, top + 0.7, v0], [u1, top + 0.7, v0]];
        self.m.quad_both(back, cedar);
        self.posts(&[u0 - 0.2, 0.0, u1 + 0.2], v1 + self.e.porch - 0.15, top - 0.1, 0.12, cedar);
        self.board(self.e.board, [-1.9, 1.9], top + 0.02, v1 + self.e.porch + 0.05, true);
        self.board(27, [u0 - 2.4, u0 - 0.4], self.under(u0 - 1.4, v1) + 1.0, v1 - 0.3, false);
        self.posts(&[u0 - 2.3, u0 - 0.5], v1 - 0.36, floor + 1.4, 0.07, OLD_WOOD);
        self.unit(Unit::Tube, [1.4, floor + 2.3, v0 + 0.22], 0., [1., 1.], WHITE);
        self.unit(Unit::Pot, [u0 - 0.3, self.e.stand(u0 - 0.3, 0.4), 0.5], 0., [1.2, 1.2], [70, 104, 140]);
        self.unit(Unit::Pot, [u1 + 0.3, self.e.stand(u1 + 0.3, 0.4), 0.5], 0., [1.2, 1.2], [176, 92, 62]);
        self.chimney();
        self.deck(cedar);
    }

    fn deck(&mut self, cedar: Paint) {
        let Some(d) = self.e.deck else { return };
        let ([u0, u1], [v0, v1], up) = (d.u, d.v, d.up);
        let boards = paint(Skin::SLATS, [170, 132, 94]);
        self.block([u0, u1], [up - 0.1, up], [v0, v1], boards, ALL);
        self.block([u0, u1], [up - 0.34, up - 0.1], [v1 - 0.16, v1], cedar, WALLS);
        self.block([u0, u0 + 0.14], [up - 0.34, up - 0.1], [v0, v1], cedar, WALLS);
        self.block([u1 - 0.14, u1], [up - 0.34, up - 0.1], [v0, v1], cedar, WALLS);
        // A step up from the edge of the road.
        let [a, b] = [d.gate - d.gate_wide / 2., d.gate + d.gate_wide / 2.];
        self.block([a, b], [self.e.stand(d.gate, v0 - 0.7) - 0.4, up - 0.03], [v0 - 0.55, v0], paint(Skin::CONCRETE, [186, 180, 170]), OPEN);
        let columns = if self.near { 5 } else { 3 };
        for k in 0..columns {
            let u = u0 + 0.2 + (u1 - u0 - 0.4) * k as f64 / (columns - 1) as f64;
            for v in [v0 + 0.4, (v0 + v1) / 2., v1 - 0.3] {
                let foot = self.under(u, v) - 0.6;
                if foot < up - 0.4 {
                    self.block([u - 0.11, u + 0.11], [foot, up - 0.1], [v - 0.11, v + 0.11], cedar, WALLS);
                }
            }
            if self.near && k > 0 {
                let before = u0 + 0.2 + (u1 - u0 - 0.4) * (k - 1) as f64 / (columns - 1) as f64;
                let low = self.under(u, v1 - 0.3).max(up - 3.);
                self.m.beam([before, up - 0.3, v1 - 0.3], [u, low + 0.3, v1 - 0.3], 0.07, 0.1, cedar, false);
            }
        }
        // Rails, with a gap where the guests come in.
        let mut rail = |p: [f64; 2], q: [f64; 2]| {
            for y in [0.5, 0.98] {
                self.m.beam([p[0], up + y, p[1]], [q[0], up + y, q[1]], 0.07, 0.07, cedar, true);
            }
            let long = (q[0] - p[0]).hypot(q[1] - p[1]);
            let n = (long / 1.5).ceil() as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                self.m.cube([p[0] + (q[0] - p[0]) * t, up + 0.52, p[1] + (q[1] - p[1]) * t], [0.09, 1.04, 0.09], cedar, OPEN);
            }
        };
        let (i, o) = (v0 + 0.06, v1 - 0.06);
        rail([u0 + 0.06, o], [u1 - 0.06, o]);
        rail([u0 + 0.06, i], [u0 + 0.06, o]);
        rail([u1 - 0.06, i], [u1 - 0.06, o]);
        rail([u0 + 0.06, i], [a, i]);
        rail([b, i], [u1 - 0.06, i]);
        // Cloth over one half, and bulbs over the other.
        let tall = up + 2.75;
        let (m0, m1) = (v1 - 3.4, v1 - 0.1);
        self.awning([u0 + 0.1, -0.2], [m0, m1], [tall, tall - 0.4], paint(Skin::AWNING, [222, 150, 64]));
        let pole = cedar;
        for (u, v, y) in [(u0 + 0.12, m0, tall), (-0.2, m0, tall), (u0 + 0.12, m1, tall - 0.4), (-0.2, m1, tall - 0.4), (u1 - 0.1, i, tall), (u1 - 0.1, o, tall)] {
            self.block([u - 0.05, u + 0.05], [up, y], [v - 0.05, v + 0.05], pole, OPEN);
        }
        self.bulbs([-0.2, tall - 0.1, m0], [u1 - 0.1, tall - 0.1, i], 14);
        self.bulbs([-0.2, tall - 0.4, m1], [u1 - 0.1, tall - 0.1, o], 14);
        self.bulbs([u1 - 0.1, tall - 0.1, i], [u1 - 0.1, tall - 0.1, o], 8);
        self.flags([u0 + 0.12, tall - 0.4, m1], [u1 - 0.1, tall + 0.1, o]);
        for u in [a - 0.35, b + 0.35] {
            self.unit(Unit::Pot, [u, up, v0 + 0.4], 0., [1.2, 1.2], [176, 92, 62]);
        }
    }

    /// The other slope of a roof whose front is a sheet of `tin`.
    fn back_slope(&mut self, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2], [y0, y1]: [f64; 2], look: Paint) {
        let (long, deep) = (u1 - u0, v1 - v0);
        let q = [[u1, y0, v0], [u0, y0, v0], [u0, y1, v1], [u1, y1, v1]];
        self.m.quad(q, [0., deep / 3., long / 3., 0.], look);
        let [a, b, c, d] = q.map(|p| [p[0], p[1] - 0.05, p[2]]);
        self.m.quad_open([d, c, b, a], [0., 0., long / 3., deep / 3.], look, [0.5, 0.3]);
    }

    /// The triangles under a ridge that runs along the front.
    fn gables(&mut self, [v0, v1]: [f64; 2], [y0, y1]: [f64; 2], [u0, u1]: [f64; 2], look: Paint) {
        let middle = (v0 + v1) / 2.;
        for (u, n) in [(u0 + 0.05, -1.), (u1 - 0.05, 1.)] {
            let k = self.m.corner([u, y0, v0], [n, 0., 0.], [0., 0.5], look, 0.9);
            self.m.corner([u, y0, v1], [n, 0., 0.], [(v1 - v0) / 3., 0.5], look, 0.9);
            self.m.corner([u, y1, middle], [n, 0., 0.], [(v1 - v0) / 6., 0.1], look, 1.);
            if n < 0. {
                self.m.triangle(k, k + 1, k + 2);
            } else {
                self.m.triangle(k + 1, k, k + 2);
            }
        }
    }

    /// A board on two legs that looks along the road, for whoever comes.
    fn standing_board(&mut self, n: usize, u: f64, v: f64, long: f64) {
        let (skin, row) = board_at(n);
        let tall = long * 0.25;
        let foot = self.e.stand(u, v);
        let (y0, y1) = (foot + 1.5, foot + 1.5 + tall);
        let (v0, v1) = (v - long, v);
        let uv = [0.004, row + 0.246, 0.996, row + 0.004];
        let look = paint(skin, WHITE).gloss(0.3);
        self.m.glow = Glow::Dusk;
        self.m.quad([[u - 0.04, y0, v0], [u - 0.04, y0, v1], [u - 0.04, y1, v1], [u - 0.04, y1, v0]], uv, look);
        self.m.quad([[u + 0.04, y0, v1], [u + 0.04, y0, v0], [u + 0.04, y1, v0], [u + 0.04, y1, v1]], uv, look);
        self.m.glow = Glow::None;
        for v in [v0 + 0.1, v1 - 0.1] {
            self.block([u - 0.035, u + 0.035], [foot - 0.3, y1 + 0.05], [v - 0.035, v + 0.035], POLE, OPEN);
        }
    }

    // --- What stands about ------------------------------------------------------------------------------------------

    fn furnish(&mut self, f: &Furnishing) {
        let (sn, cs) = f.turn.sin_cos();
        // From the axes of the thing, whose front is +z, to those of the plot.
        let at = |x: f64, y: f64, z: f64| [f.u + cs * x + sn * z, f.up + y, f.v - sn * x + cs * z];
        let near = self.near;
        // A box in the axes of the thing: its middle, and its width, height and depth.
        let slab = |m: &mut MeshMaker, [x, y, z]: V3, [w, h, d]: V3, look: Paint| m.beam(at(x - w / 2., y, z), at(x + w / 2., y, z), d, h, look, true);
        let plastic: [Rgb; 4] = [[176, 40, 38], [226, 224, 216], [44, 84, 148], [40, 112, 84]];
        // All the chairs of a place were bought together, but for a few.
        let own = (self.luck(5) * 3.99) as usize;
        match f.what {
            Furniture::Table => {
                let top = [paint(Skin::PLANKS, [172, 138, 102]), paint(Skin::METAL, [214, 210, 200]).gloss(0.4), paint(Skin::CLOTH, [188, 60, 52]).gloss(0.5)][(self.luck(6) * 2.99) as usize];
                slab(self.m, [0., 0.73, 0.], [1.15, 0.04, 0.78], top);
                if near {
                    for (x, z) in [(-0.5, 0.31), (0.5, 0.31), (-0.5, -0.31), (0.5, -0.31)] {
                        self.m.beam(at(x, 0., z), at(x, 0.71, z), 0.045, 0.045, POLE, false);
                    }
                    // Salt, pickle and a jug of water.
                    let (a, b) = (f.luck * 0.4 - 0.2, 0.75);
                    self.m.drum(at(a, b, 0.05), 0.06, 0.2, 7, POT, 0.9);
                    self.m.drum(at(a + 0.17, b, -0.03), 0.032, 0.1, 6, paint(Skin::METAL, [196, 62, 44]).gloss(0.5), 0.8);
                    self.m.drum(at(a + 0.25, b, 0.04), 0.028, 0.08, 6, paint(Skin::METAL, WHITE).gloss(0.4), 0.8);
                } else {
                    slab(self.m, [0., 0.36, 0.], [0.9, 0.7, 0.06], POLE);
                }
            }
            Furniture::Chair => {
                let tint = plastic[if f.luck < 0.78 { own } else { (f.luck * 40.) as usize % 4 }];
                if near {
                    self.unit(Unit::Chair, [f.u, f.up, f.v], f.turn, [1., 1.], tint);
                } else {
                    let look = paint(Skin::METAL, tint).gloss(0.3);
                    slab(self.m, [0., 0.32, 0.], [0.44, 0.24, 0.4], look);
                    slab(self.m, [0., 0.64, -0.24], [0.4, 0.4, 0.05], look);
                }
            }
            Furniture::Bench => {
                let long = if f.turn == 0. && f.v < 0. { 1.7 } else { 1.25 };
                slab(self.m, [0., 0.42, 0.], [long, 0.045, 0.3], OLD_WOOD);
                for x in [-long / 2. + 0.15, long / 2. - 0.15] {
                    slab(self.m, [x, 0.2, 0.], [0.05, 0.4, 0.26], OLD_WOOD);
                }
            }
            Furniture::Cot => {
                let rope = paint(Skin::CLOTH, [206, 190, 156]);
                slab(self.m, [0., 0.4, 0.], [1.8, 0.02, 0.84], rope);
                for z in [-0.44, 0.44] {
                    self.m.beam(at(-0.95, 0.41, z), at(0.95, 0.41, z), 0.06, 0.06, OLD_WOOD, true);
                }
                for x in [-0.93, 0.93] {
                    self.m.beam(at(x, 0.41, -0.44), at(x, 0.41, 0.44), 0.06, 0.06, OLD_WOOD, true);
                    for z in [-0.44, 0.44] {
                        self.m.beam(at(x, 0., z), at(x, 0.48, z), 0.07, 0.07, OLD_WOOD, true);
                    }
                }
                // A folded blanket at its head.
                slab(self.m, [-0.68, 0.47, 0.], [0.34, 0.11, 0.5], paint(Skin::CLOTH, plastic[(f.luck * 3.99) as usize]));
            }
            Furniture::Umbrella => {
                self.m.drum(at(0., 0.7, 0.), 0.03, 1.75, 6, POLE, 1.);
                let tint: [Rgb; 3] = [[198, 60, 48], [222, 160, 58], [58, 104, 156]];
                let (tint, other) = (tint[(f.luck * 2.99) as usize], [236, 230, 214]);
                let rim = |k: usize| {
                    let (s, c) = (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                    at(s * 1.35, 2.12, c * 1.35)
                };
                self.m.loose = 25;
                for k in 0..8 {
                    let (a, b, t) = (rim(k), rim(k + 1), at(0., 2.55, 0.));
                    let look = paint(Skin::CLOTH, if k % 2 == 0 { tint } else { other });
                    self.m.quad([a, b, t, t], [0., 0.4, 0.3, 0.], look);
                    let low = |p: V3| [p[0], p[1] - 0.03, p[2]];
                    self.m.quad([low(b), low(a), low(t), low(t)], [0., 0.4, 0.3, 0.], look);
                }
                self.m.loose = 0;
            }
            Furniture::Stove => {
                slab(self.m, [0., 0.06, 0.], [1.05, 0.12, 0.42], POT);
                for (x, on) in [(-0.27, true), (0.27, false)] {
                    if near {
                        self.m.drum(at(x, 0.12, 0.), 0.1, 0.04, 8, SOOT, 1.);
                    }
                    if on {
                        // The kettle that never leaves the flame.
                        self.m.glow = Glow::Always;
                        self.m.drum(at(x, 0.13, 0.), 0.075, 0.035, 8, paint(Skin::CLOTH, [70, 120, 255]), 0.8);
                        self.m.glow = Glow::None;
                        self.m.lathe(at(x, 0.17, 0.), &[[0.1, 0.], [0.14, 0.05], [0.13, 0.13], [0.06, 0.19], [0.05, 0.2], [0.02, 0.24]], if near { 10 } else { 6 }, POT);
                        if near {
                            self.m.beam(at(x - 0.11, 0.24, 0.), at(x - 0.22, 0.34, 0.), 0.035, 0.035, POT, true);
                            for (a, b) in [((-0.09, 0.32), (-0.07, 0.43)), ((-0.07, 0.43), (0.07, 0.43)), ((0.07, 0.43), (0.09, 0.32))] {
                                self.m.beam(at(x + a.0, a.1, 0.), at(x + b.0, b.1, 0.), 0.016, 0.016, SOOT, false);
                            }
                        }
                    } else {
                        self.m.lathe(at(x, 0.16, 0.), &[[0.12, 0.], [0.17, 0.04], [0.175, 0.17], [0.16, 0.17], [0.15, 0.13], [0.01, 0.13]], if near { 10 } else { 6 }, POT);
                    }
                }
            }
            Furniture::Tandoor => {
                let clay = paint(Skin::MUD, [196, 138, 98]);
                self.m.lathe(at(0., 0.2, 0.), &[[0.38, 0.], [0.44, 0.3], [0.38, 0.66], [0.25, 0.74], [0.22, 0.7]], if near { 12 } else { 7 }, clay);
                self.m.glow = Glow::Always;
                self.m.drum(at(0., 0.76, 0.), 0.21, 0.02, 10, paint(Skin::CLOTH, [190, 66, 20]), 1.);
                self.m.glow = Glow::None;
            }
            Furniture::Crates => {
                let count = 2 + (f.luck * 2.99) as usize;
                for stack in 0..2 {
                    for k in 0..count - stack {
                        let tint = plastic[(k + stack * 2 + (f.luck * 7.) as usize) % 4];
                        slab(self.m, [stack as f64 * 0.5 - 0.25 + 0.02 * (k % 2) as f64, 0.15 + 0.29 * k as f64, 0.], [0.45, 0.27, 0.34], paint(Skin::SLATS, tint).gloss(0.25));
                    }
                }
            }
            Furniture::Drum => {
                let blue = paint(Skin::METAL, [38, 82, 150]).gloss(0.35);
                self.m.drum(at(0., 0., 0.), 0.29, 0.9, if near { 12 } else { 7 }, blue, 0.94);
                if near {
                    self.m.beam(at(0.1, 0.92, 0.1), at(0.3, 1.02, 0.2), 0.02, 0.02, POT, false);
                }
            }
            Furniture::Gas => {
                if near {
                    self.unit(Unit::Gas, [f.u, f.up, f.v], f.turn, [1., 1.], WHITE);
                } else {
                    self.m.drum(at(0., 0., 0.), 0.16, 0.6, 7, paint(Skin::METAL, [176, 44, 36]).gloss(0.4), 0.9);
                }
            }
            Furniture::Basin => {
                slab(self.m, [0., 0.82, 0.], [0.5, 0.16, 0.36], paint(Skin::CONCRETE, WHITE).gloss(0.8));
                slab(self.m, [0., 0.38, -0.04], [0.14, 0.74, 0.14], paint(Skin::CONCRETE, WHITE).gloss(0.6));
                if near {
                    self.m.beam(at(0., 0.9, -0.14), at(0., 1.05, -0.14), 0.03, 0.03, POT, true);
                    self.m.beam(at(0., 1.04, -0.14), at(0., 1.04, 0.), 0.03, 0.03, POT, true);
                }
            }
            Furniture::Cooler => {
                // Cold drinks behind glass, lit day and night.
                slab(self.m, [0., 0.9, -0.05], [0.62, 1.8, 0.55], paint(Skin::METAL, [176, 32, 34]).gloss(0.5));
                self.m.glow = Glow::Always;
                self.m.quad([at(-0.25, 0.3, 0.232), at(0.25, 0.3, 0.232), at(0.25, 1.5, 0.232), at(-0.25, 1.5, 0.232)], [0.1, 0.42, 0.3, 0.02], paint(Skin::GOODS, WHITE).gloss(0.8));
                self.m.glow = Glow::None;
            }
            Furniture::Pots => {
                if near {
                    for (k, r) in [0.15, 0.13, 0.11].into_iter().enumerate() {
                        self.m.drum(at(0., k as f64 * 0.1, 0.), r, 0.1, 9, POT, 1.02);
                    }
                    // Glasses upside down on a tray.
                    for k in 0..6 {
                        self.m.drum(at(0.28 + 0.075 * f64::from(k % 3), 0., 0.08 - 0.09 * f64::from(k / 3)), 0.03, 0.1, 6, paint(Skin::GLASS, [226, 236, 232]).gloss(0.9), 0.8);
                    }
                }
            }
            Furniture::Bin => {
                self.m.drum(at(0., 0., 0.), 0.2, 0.55, if near { 9 } else { 6 }, paint(Skin::METAL, [52, 100, 74]).gloss(0.3), 1.12);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::town::check::sound;

    #[test]
    fn every_place_is_sound_and_costs_no_more_than_a_few_houses() {
        let land = world::Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap().enliven();
        for e in world::establishments_of(&land) {
            let ground = |x: f64, z: f64| land.height_at(x, z, &[]);
            let corner = [e.x - 30., e.z - 30.];
            for (finish, most) in [(Finish::Near, 11_000), (Finish::Middle, 3_600)] {
                let (mut m, mut pieces) = (MeshMaker::new(64.), vec![]);
                build(e, corner, 3, finish, &ground, &mut m, &mut pieces);
                let mesh = m.done().mesh;
                sound(&mesh, e.name);
                let triangles = mesh.indices.len() / 3;
                println!("{}: {finish:?} {triangles} triangles, {} units", e.name, pieces.len());
                assert!(triangles < most, "{} takes {triangles} triangles", e.name);
                assert!(finish == Finish::Near || pieces.is_empty());
            }
        }
    }
}
