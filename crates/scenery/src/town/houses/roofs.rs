//! Roofs: sheets, slates and slabs, and what people keep on them.
use super::*;
use crate::town::mesh::{paint, side::*, Paint};
use crate::town::skins::Skin;
use world::Roof;

/// Axes of a roof: along its ridge, up, and across.
#[derive(Clone, Copy)]
struct Axes {
    middle: [f64; 2],
    along: bool,
}
impl Axes {
    fn at(&self, p: f64, y: f64, q: f64) -> V3 {
        let [x, z] = if self.along { [p, q] } else { [q, -p] };
        [self.middle[0] + x, y, self.middle[1] + z]
    }
}

impl Works<'_> {
    /// A flat face with any number of corners, anticlockwise from outside, and u and v for each in metres.
    fn face(&mut self, corners: &[(V3, [f64; 2])], look: Paint, open: f64) {
        use crate::town::mesh::{cross, sub, unit};
        let n = unit(cross(sub(corners[1].0, corners[0].0), sub(corners[corners.len() - 1].0, corners[0].0)));
        let ids: Vec<u32> = corners.iter().map(|(p, uv)| self.m.corner(*p, n, uv.map(|v| v / 3.), look, open)).collect();
        for k in 1..ids.len() - 1 {
            self.m.triangle(ids[0], ids[k], ids[k + 1]);
        }
    }

    /// The same with its underside `thick` lower, and an edge along its first side, and with `rakes` along its ends too.
    fn slope(&mut self, corners: &[(V3, [f64; 2])], thick: f64, look: Paint, lining: Paint, rakes: bool) {
        self.face(corners, look, 1.);
        let lower: Vec<_> = corners.iter().rev().map(|(p, uv)| ([p[0], p[1] - thick, p[2]], *uv)).collect();
        self.face(&lower, lining, 0.45);
        let count = corners.len();
        for k in 0..count {
            let ([a, b], [ua, ub]) = ([corners[k].0, corners[(k + 1) % count].0], [corners[k].1, corners[(k + 1) % count].1]);
            // Edges that meet another slope at the ridge or a hip are never seen.
            if k > 0 && !(rakes && k % 2 == 1) {
                continue;
            }
            let long = (ub[0] - ua[0]).hypot(ub[1] - ua[1]);
            let down = |p: V3| [p[0], p[1] - thick, p[2]];
            self.m.quad([down(a), down(b), b, a], [0., thick / 3., long / 3., 0.], lining);
        }
    }

    pub fn roof(&mut self, n: usize) {
        let (b, mass) = (self.b, self.b.masses[n]);
        if mass.roof == Roof::Flat {
            return self.deck(n);
        }
        let slate = self.style() == HomeStyle::Timber && b.sheet_number >= 8;
        let look = if slate { paint(Skin::SLATE, shaded(b.sheet, 1.7)) } else { paint(Skin::TIN, b.sheet).gloss(0.42) };
        let lining = paint(Skin::PLANKS, shaded(b.wood, 0.9));
        let thick = if slate { 0.17 } else { 0.07 };
        let jut = if n == 0 && b.jut > 0. { b.jut } else { 0. };
        let axes = Axes { middle: [(mass.x0 + mass.x1) / 2., (mass.z0 + mass.z1 + jut) / 2.], along: mass.along };
        let (half_x, half_z) = (mass.wide() / 2., (mass.deep() + jut) / 2.);
        let (p, q) = if mass.along { (half_x, half_z) } else { (half_z, half_x) };
        // Galleries lie under the same roof.
        let e = b.eaves + if b.balcony == world::Balcony::Wood && n == 0 { 0.75 } else if b.sides != 0 && n == 0 { 0.45 } else { 0. };
        let top = mass.top() + 0.08 + thick;
        let pitch = b.pitch;
        let at = |p: f64, y: f64, q: f64| axes.at(p, y, q);
        match mass.roof {
            Roof::Shed => {
                // It falls to the back whatever the ridge says.
                let axes = Axes { along: true, ..axes };
                let (rise, over) = (mass.rise(pitch), 0.35);
                let k = rise / mass.deep();
                let (y0, y1) = (top - over * k, top + rise + if self.within(n, 0.5 * (mass.x0 + mass.x1), mass.z1 + 0.3, (mass.from + mass.floors) as i32 - 1) { 0. } else { over * k });
                let front = half_z + if y1 > top + rise { over } else { 0. };
                let long = (front + half_z + over) * (1. + k * k).sqrt();
                let w = half_x + 0.22;
                self.slope(&[(axes.at(w, y0, -half_z - over), [0., long]), (axes.at(-w, y0, -half_z - over), [w * 2., long]), (axes.at(-w, y1, front), [w * 2., 0.]), (axes.at(w, y1, front), [0., 0.])], thick, look, lining, true);
                // Walls below its ends and its high side.
                let wall = paint(Skin::PLANKS, shaded(b.wood, 1.05));
                let (lo, hi) = (mass.top(), top + rise - thick);
                self.face(&[(axes.at(half_x, lo, half_z), [0., rise]), (axes.at(half_x, lo, -half_z), [mass.deep(), rise]), (axes.at(half_x, hi, half_z), [0., 0.])], wall, 0.7);
                self.face(&[(axes.at(-half_x, lo, -half_z), [0., rise]), (axes.at(-half_x, lo, half_z), [mass.deep(), rise]), (axes.at(-half_x, hi, half_z), [mass.deep(), 0.])], wall, 0.7);
                self.m.quad([axes.at(-half_x, lo, half_z), axes.at(half_x, lo, half_z), axes.at(half_x, hi, half_z), axes.at(-half_x, hi, half_z)], [0., rise / 3., half_x * 2. / 3., 0.], wall);
            }
            Roof::Hip if p > q * 1.02 || q > p => {
                let (axes, p, q) = if p >= q { (axes, p, q) } else { (Axes { along: !axes.along, ..axes }, q, p) };
                let at = |p: f64, y: f64, q: f64| axes.at(p, y, q);
                let (pe, qe) = (p + e, q + e);
                let ridge = pe - qe;
                let (low, high) = (top - e * pitch, top + q * pitch);
                let long = qe * (1. + pitch * pitch).sqrt();
                for s in [1., -1.] {
                    self.slope(&[(at(-pe * s, low, qe * s), [0., long]), (at(pe * s, low, qe * s), [pe * 2., long]), (at(ridge * s, high, 0.), [pe + ridge, 0.]), (at(-ridge * s, high, 0.), [pe - ridge, 0.])], thick, look, lining, false);
                    self.slope(&[(at(pe * s, low, qe * s), [0., long]), (at(pe * s, low, -qe * s), [qe * 2., long]), (at(ridge * s, high, 0.), [qe, 0.])], thick, look, lining, false);
                }
                self.ridge(at(-ridge, high, 0.), at(ridge, high, 0.), slate, look);
                if self.near {
                    for (a, b) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
                        self.ridge(at(pe * a, low, qe * b), at(ridge * a, high, 0.), slate, look);
                    }
                }
                if !slate && b.home.floors > 1 && self.luck(50) < 0.45 {
                    self.dormer(low + (q * 0.75 + e) * pitch, mass, e);
                }
            }
            _ => {
                let over = 0.45 + b.eaves * 0.35 + if b.sides & (LEFT | RIGHT) != 0 && b.balcony == world::Balcony::Wood { 0.6 } else { 0. };
                let (pe, qe) = (p + over, q + e);
                let (low, high) = (top - e * pitch, top + q * pitch);
                let long = qe * (1. + pitch * pitch).sqrt();
                for s in [1., -1.] {
                    self.slope(&[(at(-pe * s, low, qe * s), [0., long]), (at(pe * s, low, qe * s), [pe * 2., long]), (at(pe * s, high, 0.), [pe * 2., 0.]), (at(-pe * s, high, 0.), [0., 0.])], thick, look, lining, true);
                }
                self.ridge(at(-pe, high, 0.), at(pe, high, 0.), slate, look);
                // Boards close the ends, and in many the wall goes on up to the ridge.
                let wall = if self.luck(51) < 0.55 || self.style() == HomeStyle::Timber { paint(Skin::PLANKS, shaded(b.wood, 1.1)) } else { paint(Skin::PLASTER, b.paint) };
                let (lo, hi) = (mass.top(), high - thick);
                let rise = hi - lo;
                for s in [1., -1.] {
                    self.face(&[(at(p * s, lo, q * s), [0., rise]), (at(p * s, lo, -q * s), [q * 2., rise]), (at(p * s, hi, 0.), [q, 0.])], wall, 0.72);
                    if self.near && rise > 1.3 {
                        // A small window lights the loft, and rafters carry the overhang.
                        let n = if axes.along { [s, 0.] } else { [0., -s] };
                        let luck = if self.dark { 255 } else { (self.luck(52) * 254.) as u8 };
                        self.lit_unit(Unit::WindowWood, at(p * s + s * 0.18, lo + 0.12, 0.), n, [0.5, (rise * 0.4).min(1.) * 0.7], b.wood, luck);
                    }
                    if self.near {
                        for e in [1., -1.] {
                            self.m.beam(at(pe * s, low - 0.1, qe * e), at(pe * s, high - 0.1, 0.), 0.05, 0.24, paint(Skin::PLANKS, if slate { b.wood } else { b.trim }), true);
                        }
                    }
                }
                if self.near && slate {
                    let count = (p * 2. / 1.1) as i32;
                    for k in 0..=count {
                        let x = -p + p * 2. * f64::from(k) / f64::from(count);
                        for s in [1., -1.] {
                            self.m.beam(at(x, low + 0.05 * pitch - thick - 0.05, qe * s * 0.985), at(x, top - thick - 0.05, q * s), 0.1, 0.12, paint(Skin::PLANKS, b.wood), true);
                        }
                    }
                }
            }
        }
    }

    fn ridge(&mut self, a: V3, b: V3, slate: bool, look: Paint) {
        if self.near {
            let wood = paint(Skin::PLANKS, shaded(self.b.wood, 0.8));
            let up = |p: V3| [p[0], p[1] + 0.03, p[2]];
            self.m.beam(up(a), up(b), if slate { 0.2 } else { 0.26 }, if slate { 0.16 } else { 0.07 }, if slate { wood } else { Paint { skin: Skin::METAL, ..look } }, true);
        }
    }

    /// A gabled window that stands on the front slope.
    fn dormer(&mut self, y: f64, mass: Mass, eaves: f64) {
        let x = (mass.x0 + mass.x1) / 2.;
        let (w, tall) = (1.9, 1.25);
        let z1 = mass.z1 + self.b.jut - (mass.deep() * 0.12) + eaves * 0.1;
        let z0 = z1 - 2.4;
        let y0 = y - 1.1;
        let look = paint(Skin::PLASTER, self.b.paint);
        self.m.cube([x, y0 + tall / 2., (z0 + z1) / 2.], [w, tall, z1 - z0], look, F | L | R);
        let sheet = paint(Skin::TIN, self.b.sheet).gloss(0.42);
        let lining = paint(Skin::PLANKS, self.b.wood);
        let (top, high, o) = (y0 + tall, y0 + tall + 0.62, 0.3);
        let half = w / 2.;
        for s in [1., -1.] {
            let c = [[x + s * (half + o), top - o * 0.6, z1 + o], [x + s * (half + o), top - o * 0.6, z0], [x, high, z0], [x, high, z1 + o]];
            let uv = [[0., 1.5], [2.7, 1.5], [2.7, 0.], [0., 0.]];
            let mut corners: Vec<_> = c.into_iter().zip(uv).collect();
            if s < 0. {
                corners = vec![corners[1], corners[0], corners[3], corners[2]];
            }
            self.slope(&corners, 0.05, sheet, lining, true);
        }
        self.face(&[([x - half, top, z1], [0., 0.6]), ([x + half, top, z1], [w, 0.6]), ([x, high - 0.05, z1], [half, 0.])], look, 0.8);
        let luck = if self.dark { 255 } else { (self.luck(53) * 254.) as u8 };
        if self.near {
            self.lit_unit(Unit::WindowWood, [x, y0 + 0.12, z1 + 0.18], [0., 1.], [0.75, 0.75], self.b.paint, luck);
        }
    }

    /// A flat roof with its parapet.
    fn deck(&mut self, n: usize) {
        let (b, mass) = (self.b, self.b.masses[n]);
        let mud = self.style() == HomeStyle::Mud;
        let jut = if n == 0 && mass.from == 0 { b.jut } else { 0. };
        let (x0, x1, z0, z1) = (mass.x0, mass.x1, mass.z0, mass.z1 + jut);
        let y = mass.top();
        let (w, d) = (x1 - x0, z1 - z0);
        let middle = [(x0 + x1) / 2., 0., (z0 + z1) / 2.];
        let floor = if mud { paint(Skin::MUD, [206, 190, 164]) } else { paint(Skin::ROOF, [214, 210, 202]) };
        self.m.quad_open([[x0, y + 0.13, z1], [x1, y + 0.13, z1], [x1, y + 0.13, z0], [x0, y + 0.13, z0]], [0., d / 3., w / 3., 0.], floor, [0.85, 0.85]);
        // The slab reaches out over the wall.
        let out = if mud { 0.12 } else { 0.34 };
        let edge = if mud { paint(Skin::PLANKS, [120, 84, 60]) } else { paint(Skin::CONCRETE, [196, 190, 180]) };
        self.m.box_open([middle[0], y + 0.03, middle[2]], [w + out * 2., 0.16, d + out * 2.], edge, ALL, 3., [0.9, 1.]);
        let style = self.style();
        let r = self.luck(60 + n as i32);
        let tall = if mud { 0.42 } else if style == HomeStyle::Tower { 1.1 } else { 0.55 + r * 0.4 };
        let look = if mud { paint(Skin::MUD, [128, 62, 50]) } else { self.parapet_look() };
        let railing = !mud && style != HomeStyle::Tower && self.luck(62) < 0.3;
        for side in SIDES {
            let mut f = Face::of(&Mass { z1, ..mass }, side);
            f.long -= 0.002;
            // No parapet where a higher block goes on.
            let inner = f.at(f.long / 2., 0., -0.4);
            let outer = f.at(f.long / 2., 0., 0.4);
            if self.within(n, outer[0], outer[2], (mass.from + mass.floors) as i32) {
                continue;
            }
            let (mut a, mut c) = (0., f.long);
            // Where the higher block stands on this one, the wall is its own.
            if self.within(n, inner[0], inner[2], (mass.from + mass.floors) as i32) || [0.08, 0.92].iter().any(|k| { let p = f.at(f.long * k, 0., -0.4); self.within(n, p[0], p[2], (mass.from + mass.floors) as i32) }) {
                let free: Vec<f64> = (0..=16).map(|k| f64::from(k) / 16. * f.long).filter(|s| { let p = f.at(*s, 0., -0.3); !self.within(n, p[0], p[2], (mass.from + mass.floors) as i32) }).collect();
                let (Some(&s0), Some(&s1)) = (free.first(), free.last()) else { continue };
                (a, c) = (s0, s1);
            }
            if c - a < 0.6 {
                continue;
            }
            if railing && self.near {
                let count = (c - a).round().max(1.);
                for k in 0..count as i32 {
                    let s = a + (c - a) * (f64::from(k) + 0.5) / count;
                    self.unit(Unit::RailIron, f.at(s, y + 0.1, -0.06), f.n, [(c - a) / count, 0.95], b.trim);
                }
                continue;
            }
            if railing {
                self.m.quad_both(f.rect([a, c], [y + 0.1, y + 1.], -0.06), paint(Skin::RAIL_IRON, b.trim));
                continue;
            }
            let (long, thick) = (c - a, 0.16);
            self.m.quad(f.rect([a, c], [y + 0.1, y + 0.1 + tall], 0.02), [0., tall / 3., long / 3., 0.], look);
            let back = f.rect([a, c], [y + 0.1, y + 0.1 + tall], 0.02 - thick);
            self.m.quad_open([back[1], back[0], back[3], back[2]], [0., tall / 3., long / 3., 0.], look, [0.6, 0.9]);
            let y1 = y + 0.1 + tall;
            self.m.quad([f.at(a, y1, 0.02), f.at(c, y1, 0.02), f.at(c, y1, 0.02 - thick), f.at(a, y1, 0.02 - thick)], [0., 0.05, long / 3., 0.], paint(if mud { Skin::MUD } else { Skin::CONCRETE }, [206, 198, 186]));
            if mud {
                // Winter fuel dries along the edge.
                if self.near {
                    let count = long.round().max(1.);
                    for k in 0..count as i32 {
                        self.unit(Unit::Brush, f.at(a + long * (f64::from(k) + 0.5) / count, y1, -0.08), f.n, [long / count, 0.8 + r * 0.5], [255; 3]);
                    }
                } else {
                    self.m.cube(mid(f.at(a, y1 + 0.13, -0.08), f.at(c, y1 + 0.13, -0.08)), if side == FRONT || side == BACK { [long, 0.26, 0.4] } else { [0.4, 0.26, long] }, paint(Skin::LOGS, [150, 124, 98]), OPEN);
                }
            }
        }
        self.on_deck(n, y + 0.1, [x0, x1, z0, z1]);
    }

    fn parapet_look(&self) -> Paint {
        match self.style() {
            HomeStyle::Brick => paint(Skin::BRICK, [232, 220, 210]),
            _ if self.b.paint_number == 10 || self.b.paint_number == 11 => paint(Skin::CONCRETE, self.b.paint),
            _ => paint(Skin::PLASTER, self.b.paint),
        }
    }

    /// Water, warm water, television, washing, and columns for the next floor.
    fn on_deck(&mut self, n: usize, y: f64, [x0, x1, z0, z1]: [f64; 4]) {
        let storey = self.b.masses[n].from + self.b.masses[n].floors;
        let free = |w: &Self, x: f64, z: f64| x > x0 + 0.7 && x < x1 - 0.7 && z > z0 + 0.7 && z < z1 - 0.7 && !w.within(n, x, z, storey as i32);
        let spot = |w: &Self, k: i32| {
            let (x, z) = (x0 + (x1 - x0) * w.luck(70 + k * 2 + n as i32 * 20), z0 + (z1 - z0) * w.luck(71 + k * 2 + n as i32 * 20));
            free(w, x, z).then_some((x, z))
        };
        let mud = self.style() == HomeStyle::Mud;
        if self.b.unfinished && storey == self.b.home.floors && n + 1 == self.b.masses.len() {
            let look = paint(Skin::CONCRETE, [186, 182, 174]);
            for (x, z) in [(x0 + 0.2, z0 + 0.2), (x1 - 0.2, z0 + 0.2), (x0 + 0.2, z1 - 0.2), (x1 - 0.2, z1 - 0.2), ((x0 + x1) / 2., z1 - 0.2), ((x0 + x1) / 2., z0 + 0.2)] {
                let tall = 0.9 + self.luck(61) * 0.9;
                self.m.cube([x, y + tall / 2., z], [0.28, tall, 0.28], look, OPEN);
                if self.near {
                    for (a, b) in [(0.08, 0.08), (-0.08, 0.08), (0.08, -0.08), (-0.08, -0.08)] {
                        self.m.beam([x + a, y + tall, z + b], [x + a * 1.6, y + tall + 0.7, z + b * 1.4], 0.022, 0.022, paint(Skin::METAL, [118, 74, 52]), false);
                    }
                }
            }
        }
        if !mud {
            let count = 1 + i32::from(self.b.home.floors > 2 || self.b.trade == Trade::Hotel);
            for k in 0..count {
                if let Some((x, z)) = spot(self, k) {
                    let tint = [[26, 26, 28], [26, 26, 28], [226, 226, 220], [40, 74, 120]][(self.luck(85 + k) * 3.99) as usize];
                    self.m.cube([x, y + 0.22, z], [1.25, 0.44, 1.25], paint(Skin::BRICK, [206, 190, 178]), OPEN);
                    if self.near {
                        self.unit(Unit::Tank, [x, y + 0.44, z], [0., 1.], [1., 1.], tint);
                    } else {
                        self.m.drum([x, y + 0.44, z], 0.55, 1.15, 7, paint(Skin::METAL, tint).gloss(0.4), 0.85);
                    }
                }
            }
        }
        if let Some((x, z)) = spot(self, 3) {
            if self.luck(88) < 0.42 {
                self.unit(Unit::Solar, [x, y, z], [0., 1.], [1., 1.], [255; 3]);
            } else if self.luck(88) < 0.8 {
                self.unit(Unit::Dish, [x, y, z], [0., 1.], [1., 1.], [255; 3]);
            }
        }
        // A line of washing.
        if self.near && self.luck(89) < 0.45 && (x1 - x0) > 4. {
            let z = z1 - 1.1;
            let colours: [Rgb; 6] = [[186, 74, 62], [222, 214, 196], [72, 104, 150], [206, 164, 82], [120, 74, 112], [92, 132, 112]];
            for k in 0..5 {
                let x = x0 + 0.9 + f64::from(k) * 0.62;
                if x < x1 - 0.9 && free(self, x, z) {
                    let c = colours[(self.luck(100 + k) * 5.99) as usize];
                    self.m.quad_both([[x, y + 0.75, z], [x + 0.48, y + 0.78, z + 0.05], [x + 0.48, y + 1.6, z], [x, y + 1.6, z]], paint(Skin::CLOTH, c));
                }
            }
            self.m.beam([x0 + 0.5, y + 1.62, z], [x1 - 0.5, y + 1.62, z], 0.015, 0.015, paint(Skin::METAL, [60; 3]), false);
            for x in [x0 + 0.5, x1 - 0.5] {
                self.m.cube([x, y + 0.82, z], [0.05, 1.64, 0.05], paint(Skin::METAL, [120, 116, 108]), WALLS);
            }
        }
        if mud && self.luck(91) < 0.5 {
            // Prayer flags run from a pole to the corners.
            let (x, z) = ((x0 + x1) / 2., (z0 + z1) / 2.);
            if !free(self, x, z) {
                return;
            }
            self.m.cube([x, y + 1.7, z], [0.07, 3.4, 0.07], paint(Skin::PLANKS, [170, 140, 110]), WALLS);
            if self.near {
                for (a, b) in [(x0 + 0.2, z1 - 0.2), (x1 - 0.2, z0 + 0.2)] {
                    let long = (a - x).hypot(b - z);
                    let drop = |p: f64| y + 3.3 - 2.5 * p - 0.5 * (p * std::f64::consts::PI).sin();
                    for k in 0..4 {
                        let (p, q) = (f64::from(k) / 4., f64::from(k + 1) / 4.);
                        let at = |p: f64, d: f64| [x + (a - x) * p, drop(p) - d, z + (b - z) * p];
                        let c = [at(p, 0.3), at(q, 0.3), at(q, 0.), at(p, 0.)];
                        let uv = [p * long / 3., 0.12, q * long / 3., 0.];
                        self.m.quad(c, uv, paint(Skin::FLAGS, [255; 3]));
                        self.m.quad([c[1], c[0], c[3], c[2]], uv, paint(Skin::FLAGS, [255; 3]));
                    }
                }
            }
        }
    }
}

fn mid(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|k| (a[k] + b[k]) / 2.)
}
