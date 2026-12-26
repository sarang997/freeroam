//! Balconies, galleries, shopfronts and boards.
use super::*;
use crate::town::mesh::{paint, side::*, Glow, Paint};
use crate::town::skins::{board_at, Skin};
use world::Balcony;

impl Works<'_> {
    pub fn balconies(&mut self) {
        let b = self.b;
        if b.balcony == Balcony::None {
            return;
        }
        for (n, mass) in b.masses.iter().enumerate() {
            if n > 0 && mass.from == 0 {
                continue;
            }
            for side in SIDES.into_iter().filter(|s| b.sides & s != 0) {
                let face = Face::of(mass, side);
                let first = mass.from.max(1);
                for storey in first..mass.from + mass.floors {
                    if b.balcony == Balcony::Wood {
                        // Only the upper floor of a small house has a gallery, and both of a tall one.
                        self.gallery(&face, storey as i32, storey + 1 == mass.from + mass.floors);
                    } else if side == FRONT || storey + 1 == b.home.floors {
                        self.balcony(&face, storey as i32, storey + 1 == mass.from + mass.floors);
                    }
                }
            }
        }
    }

    /// A slab with a railing, along the whole side.
    fn balcony(&mut self, face: &Face, storey: i32, top: bool) {
        let b = self.b;
        let (y, deep, long) = (level(storey), 1.05, face.long);
        let slab = paint(Skin::CONCRETE, shaded(b.paint, 0.86));
        let across = face.n[0].abs() > 0.5;
        let block = |s: f64, y: f64, out: f64, [w, h, d]: V3| (face.at(s, y, out), if across { [d, h, w] } else { [w, h, d] });
        let (at, size) = block(long / 2., y - 0.08, deep / 2., [long, 0.16, deep]);
        self.m.box_open(at, size, slab, ALL, 3., [0.85, 0.9]);
        let count = (long / 1.).round().max(2.);
        let step = long / count;
        if b.balcony == Balcony::Solid {
            let wall = paint(Skin::PLASTER, b.paint);
            let (at, size) = block(long / 2., y + 0.42, deep - 0.05, [long, 0.84, 0.1]);
            self.m.box_open(at, size, wall, OPEN, 3., [0.9, 1.]);
            for s in [0.05, long - 0.05] {
                let (at, size) = block(s, y + 0.42, deep / 2. - 0.05, [0.1, 0.84, deep - 0.1]);
                self.m.box_open(at, size, wall, OPEN, 3., [0.8, 0.95]);
            }
            let (at, size) = block(long / 2., y + 0.88, deep - 0.05, [long + 0.06, 0.08, 0.18]);
            self.m.cube(at, size, paint(Skin::CONCRETE, b.trim), ALL);
        } else if self.near {
            for k in 0..count as i32 {
                self.unit(Unit::RailIron, face.at(step * (f64::from(k) + 0.5), y, deep - 0.05), face.n, [step, 1.], b.trim);
            }
            for (s, n) in [(0.04, [-face.u[0], -face.u[1]]), (long - 0.04, face.u)] {
                self.unit(Unit::RailIron, face.at(s, y, deep / 2.), n, [deep - 0.1, 1.], b.trim);
            }
        } else {
            self.m.quad_both(face.rect([0., long], [y, y + 0.95], deep - 0.05), paint(Skin::RAIL_IRON, b.trim));
        }
        // Slender columns carry the ends, down to the street.
        if self.luck(40) < 0.55 && storey == 1 && face.side == FRONT {
            let up = if top { level(storey + 1) } else { b.masses[0].top() };
            let bays = (long / 3.2).round().max(1.);
            for k in 0..=bays as i32 {
                let s = (long * f64::from(k) / bays).clamp(0.14, long - 0.14);
                let p = face.at(s, 0., deep - 0.16);
                let foot = self.under(p[0], p[2]).min(0.) - 0.4;
                let look = if b.stone { paint(Skin::RUBBLE, [226, 218, 206]) } else { paint(Skin::CONCRETE, shaded(b.paint, 1.02)) };
                self.m.box_open([p[0], (up + foot) / 2., p[2]], [0.24, up - foot, 0.24], look, WALLS, 3., [0.8, 0.8]);
            }
        }
        if self.near && self.luck(41 + storey) < 0.6 {
            // Flowers in old tins.
            for k in 0..3 {
                let s = long * self.luck(110 + storey * 5 + k);
                let c = [[176, 92, 62], [70, 104, 140], [204, 170, 80]][k as usize];
                self.unit(Unit::Pot, face.at(s.clamp(0.4, long - 0.4), y, deep - 0.25), face.n, [1., 1.], c);
            }
        }
    }

    /// The projecting timber gallery of the old houses, on joists, with carved boards and here and there glazing.
    fn gallery(&mut self, face: &Face, storey: i32, top: bool) {
        let b = self.b;
        let deep = 1.0;
        let wood = b.wood;
        let (y, long) = (level(storey), face.long);
        let has = |side: u8| b.sides & side != 0;
        // Galleries of two sides meet around the corner.
        let (from, to) = match face.side {
            FRONT => (if has(RIGHT) { -deep } else { 0. }, if has(LEFT) { deep } else { 0. }),
            BACK => (if has(LEFT) { -deep } else { 0. }, if has(RIGHT) { deep } else { 0. }),
            _ => (0., 0.),
        };
        let (s0, s1) = (from, long + to);
        let across = face.n[0].abs() > 0.5;
        let (width, middle) = (s1 - s0, (s0 + s1) / 2.);
        let planks = paint(Skin::PLANKS, wood);
        let dark = paint(Skin::PLANKS, shaded(wood, 0.78));
        let block = |w: &mut Self, s: f64, y: f64, out: f64, [wide, h, d]: V3, look: Paint, open: f64| {
            w.m.box_open(face.at(s, y, out), if across { [d, h, wide] } else { [wide, h, d] }, look, ALL, 3., [open, open]);
        };
        block(self, middle, y - 0.06, deep / 2., [width, 0.1, deep], planks, 0.7);
        let high = if top { 2.62 } else { STOREY - 0.2 };
        // The beam that the posts carry.
        block(self, middle, y + high + 0.07, deep - 0.08, [width, 0.16, 0.15], dark, 0.75);
        let closed = self.luck(43 + i32::from(face.side));
        // Boards stand below the railing on some, carved panels on others.
        let boarded = closed < 0.5;
        if boarded || !self.near {
            let skin = if closed < 0.25 { Skin::CARVED } else { Skin::PLANKS };
            let look = if self.near || boarded { paint(skin, shaded(wood, 1.12)) } else { paint(Skin::RAIL_WOOD, wood) };
            let q = face.rect([s0, s1], [y, y + 0.92], deep - 0.04);
            if look.skin == Skin::RAIL_WOOD {
                self.m.quad_both(q, look);
            } else {
                self.m.quad(q, [s0 / 3., 0.92 / 3., s1 / 3., 0.], look);
                self.m.quad_open([q[1], q[0], q[3], q[2]], [0., 0.92 / 3., width / 3., 0.], look, [0.4, 0.6]);
            }
            for (s, seen) in [(s0, from >= 0.), (s1, to <= 0.)] {
                if seen {
                    let e = [face.at(s, y, 0.), face.at(s, y, deep - 0.04), face.at(s, y + 0.92, deep - 0.04), face.at(s, y + 0.92, 0.)];
                    self.m.quad([e[0], e[1], e[2], e[3]], [0., 0.3, 0.33, 0.], if look.skin == Skin::RAIL_WOOD { planks } else { look });
                    self.m.quad([e[1], e[0], e[3], e[2]], [0., 0.3, 0.33, 0.], if look.skin == Skin::RAIL_WOOD { planks } else { look });
                }
            }
            block(self, middle, y + 0.95, deep - 0.04, [width, 0.07, 0.13], dark, 0.95);
        } else {
            let count = width.round().max(2.);
            let step = width / count;
            for k in 0..count as i32 {
                self.unit(Unit::RailWood, face.at(s0 + step * (f64::from(k) + 0.5), y, deep - 0.06), face.n, [step, 1.], wood);
            }
            for (s, n, seen) in [(s0 + 0.05, [-face.u[0], -face.u[1]], from >= 0.), (s1 - 0.05, face.u, to <= 0.)] {
                if seen {
                    self.unit(Unit::RailWood, face.at(s, y, deep / 2.), n, [deep - 0.1, 1.], wood);
                }
            }
        }
        let bays = (width / 1.55).round().max(2.);
        let step = width / bays;
        for k in 0..=bays as i32 {
            let s = (s0 + step * f64::from(k)).clamp(s0 + 0.08, s1 - 0.08);
            if self.near {
                self.unit(Unit::Post, face.at(s, y, deep - 0.08), face.n, [1., high / 2.], wood);
            } else {
                self.m.quad_open(face.rect([s - 0.09, s + 0.09], [y + 0.95, y + high], deep), [0., 0.6, 0.06, 0.], planks, [0.85, 0.7]);
            }
            // Joists show below the floor.
            if self.near {
                for j in [0., 0.5] {
                    let s = s + step * j;
                    if s < s1 - 0.05 {
                        self.m.beam(face.at(s, y - 0.18, 0.), face.at(s, y - 0.18, deep + 0.14), 0.12, 0.14, dark, true);
                    }
                }
            }
        }
        // Part of it is closed with shutters and glass against the cold.
        let share = if face.side == FRONT { 0.35 } else { 0.5 };
        for k in 0..bays as i32 {
            let r = self.luck(130 + storey * 17 + k * 3 + i32::from(face.side) * 29);
            if r < share && self.luck(47) < 0.55 {
                let s = s0 + step * (f64::from(k) + 0.5);
                let luck = if self.dark { 255 } else { (r / share * 254.) as u8 };
                if self.near {
                    self.lit_unit(Unit::Glazing, face.at(s, y + 0.98, deep - 0.08), face.n, [step / 1.5, (high - 0.98) / 1.44], shaded(wood, 1.15), luck);
                } else {
                    self.m.loose = luck;
                    let u = f64::from(k % 2) * 0.5;
                    self.m.quad_open(face.rect([s - step / 2., s + step / 2.], [y + 0.98, y + high], deep - 0.05), [u + 0.02, 0.7, u + 0.48, 0.24], paint(Skin::WINDOW_KULLU, [255; 3]), [0.8, 0.6]);
                    self.m.loose = 0;
                }
            }
        }
    }

    /// Everything at the street door.
    pub fn front(&mut self) {
        let b = self.b;
        let mass = b.masses[0];
        let face = Face::of(&mass, FRONT);
        let row = world::Building::in_row(&b.home);
        let trading = matches!(b.trade, Trade::Store | Trade::Dhaba | Trade::Workshop);
        if row {
            // A raised step along the street.
            let deep = if trading { 1.15 } else { 0.8 };
            let (s0, s1) = if trading { (0., face.long) } else { (face.long / 2. - 1.1, face.long / 2. + 1.1) };
            let p = face.at((s0 + s1) / 2., -0.26, deep / 2.);
            self.m.box_open(p, [s1 - s0, 0.5, deep], paint(Skin::CONCRETE, [182, 178, 168]), F | L | R | T, 3., [0.6, 0.9]);
        }
        match b.trade {
            Trade::Hotel => self.hotel(&face),
            Trade::Homestay => {
                self.board(&face, [face.long / 2. + 0.75, face.long / 2. + 2.35], [2.32, 2.76], 0.06, if self.luck(140) < 0.7 { 11 } else { 23 }, false);
            }
            _ if trading => self.shops(&face),
            _ => {}
        }
        if self.near && !trading {
            for (k, s) in [face.long / 2. - 1.0, face.long / 2. + 1.05].into_iter().enumerate() {
                if self.luck(141 + k as i32) < 0.5 {
                    self.unit(Unit::Pot, face.at(s, -0.01, 0.35), face.n, [1.2, 1.2], [[176, 92, 62], [70, 104, 140]][k]);
                }
            }
        }
    }

    /// A painted board on a frame. `n` is its number in `BOARDS`.
    fn board(&mut self, face: &Face, [s0, s1]: [f64; 2], [y0, y1]: [f64; 2], out: f64, n: usize, lit: bool) {
        let (skin, row) = board_at(n);
        let q = [face.at(s0, y0, out), face.at(s1, y0, out), face.at(s1, y1, out + 0.08), face.at(s0, y1, out + 0.08)];
        self.m.glow = if lit { Glow::Dusk } else { Glow::None };
        self.m.quad(q, [0.004, row + 0.246, 0.996, row + 0.004], paint(skin, [255; 3]).gloss(0.35));
        self.m.glow = Glow::None;
        let steel = paint(Skin::METAL, [120, 122, 122]);
        let long = s1 - s0;
        self.m.quad([face.at(s0, y1, out + 0.08), face.at(s1, y1, out + 0.08), face.at(s1, y1, 0.), face.at(s0, y1, 0.)], [0., 0.04, long / 3., 0.], steel);
        self.m.quad_open([face.at(s0, y0, 0.), face.at(s1, y0, 0.), q[1], q[0]], [0., 0.04, long / 3., 0.], steel, [0.4, 0.5]);
        self.m.quad([face.at(s0, y0, 0.), q[0], q[3], face.at(s0, y1, 0.)], [0., 0.2, 0.04, 0.], steel);
        self.m.quad([q[1], face.at(s1, y0, 0.), face.at(s1, y1, 0.), q[2]], [0., 0.2, 0.04, 0.], steel);
    }

    fn hotel(&mut self, face: &Face) {
        let b = self.b;
        let n = [8, 11, 8, 23][(self.luck(142) * 3.99) as usize];
        let (long, top) = (face.long, b.masses[0].top());
        // Its name stands above the entrance, and once more high up where the road sees it from afar.
        let out = 0.06 + b.jut;
        self.board(face, [long * 0.18, long * 0.82], [2.42, 3.02], 0.1, n, true);
        let y = if b.masses[0].roof == world::Roof::Flat { top + 0.75 } else { top - 1.05 };
        let wide = (long * 0.62).min(5.2);
        let out = if b.balcony != Balcony::None && b.masses[0].roof != world::Roof::Flat { 1.06 } else { out };
        self.board(face, [(long - wide) / 2., (long + wide) / 2.], [y, y + wide * 0.2], out, n, true);
        // A canopy over the door.
        let z = 1.5;
        let c = face.at(long / 2., 2.36, z / 2.);
        self.m.cube(c, [3., 0.14, z], paint(Skin::CONCRETE, shaded(b.trim, 1.05)), ALL);
        for s in [-1.35, 1.35] {
            let p = face.at(long / 2. + s, 0., z - 0.15);
            self.m.cube([p[0], 1.05, p[2]], [0.2, 2.5, 0.2], paint(Skin::RUBBLE, [228, 220, 208]), WALLS);
        }
    }

    fn shops(&mut self, face: &Face) {
        let b = self.b;
        let count = ((face.long / 2.75).round() as usize).max(1);
        let wide = face.long / count as f64;
        let list: &[usize] = match b.trade {
            Trade::Dhaba => &[21, 1, 3, 23, 21, 1],
            Trade::Workshop => &[6, 14, 17, 12, 6, 14],
            _ => &[0, 5, 7, 9, 10, 13, 16, 20, 22, 2, 4, 15, 18, 19, 0, 9],
        };
        let real = b.home.y * 5.;
        let up = b.jut;
        let awning = self.luck(150);
        for k in 0..count {
            let (s0, s1) = (wide * k as f64, wide * (k + 1) as f64);
            let r = |salt: i32| hash2(b.home.seed + k as i32, salt, 978);
            let mut n = list[((r(1) * list.len() as f64) as usize).min(list.len() - 1)];
            // Shawls and tents are not for the plains.
            if real < 900. && matches!(n, 9 | 10 | 22) {
                n = 0;
            }
            let covered = awning < 0.62;
            self.board(face, [s0 + 0.06, s1 - 0.06], if covered { [2.5, 3.08] } else { [2.46, 3.06] }, 0.1 + up * 0.0, n, r(2) < 0.6);
            if covered {
                self.awning(face, [s0 + 0.03, s1 - 0.03], r(3), r(4));
            }
            if self.near {
                if r(2) < 0.75 {
                    self.unit(Unit::Tube, face.at((s0 + s1) / 2., 2.4, 0.14), face.n, [1., 1.], [255; 3]);
                }
                self.wares(face, [s0, s1], r(5), k);
            }
        }
    }

    /// Striped cloth, tin or a blue sheet on two poles.
    fn awning(&mut self, face: &Face, [s0, s1]: [f64; 2], r: f64, s: f64) {
        let (y0, y1, out) = (2.42, 2.08 + s * 0.12, 1.25 + s * 0.45);
        let cloth: [Rgb; 6] = [[176, 62, 52], [62, 104, 150], [72, 122, 90], [206, 162, 74], [70, 110, 176], [150, 148, 142]];
        let tint = cloth[(r * 5.99) as usize];
        let look = if r < 0.45 { paint(Skin::AWNING, tint) } else if r < 0.72 { paint(Skin::CLOTH, tint) } else { paint(Skin::TIN, shaded(tint, 1.05)).gloss(0.3) };
        let [a, b, c, d] = [face.at(s0, y1, out), face.at(s1, y1, out), face.at(s1, y0, 0.1), face.at(s0, y0, 0.1)];
        let long = s1 - s0;
        self.m.quad([a, b, c, d], [0., out / 3., long / 3., 0.], look);
        let low = |p: V3| [p[0], p[1] - 0.03, p[2]];
        self.m.quad_open([low(d), low(c), low(b), low(a)], [0., 0., long / 3., out / 3.], look, [0.4, 0.6]);
        if r < 0.72 {
            // The hem hangs down.
            let hem = |p: V3| [p[0], p[1] - 0.2, p[2]];
            self.m.quad([hem(a), hem(b), b, a], [0., 0.07, long / 3., 0.], look);
            self.m.quad([hem(b), hem(a), a, b], [0., 0.07, long / 3., 0.], look);
        }
        for s in [s0 + 0.05, s1 - 0.05] {
            let p = face.at(s, 0., out - 0.05);
            self.m.cube([p[0], y1 / 2. - 0.15, p[2]], [0.05, y1 + 0.3, 0.05], paint(Skin::METAL, [110, 112, 112]), WALLS);
        }
    }

    /// What stands in front of a shop.
    fn wares(&mut self, face: &Face, [s0, s1]: [f64; 2], r: f64, k: usize) {
        let b = self.b;
        let at = |s: f64, out: f64| face.at(s0 + (s1 - s0) * s, -0.01, out);
        let fruit: [Rgb; 5] = [[196, 48, 40], [224, 138, 42], [214, 186, 60], [96, 142, 54], [150, 46, 54]];
        match b.trade {
            Trade::Store => {
                for j in 0..3 {
                    let q = hash2(b.home.seed + k as i32 * 7, 40 + j, 978);
                    let s = 0.16 + 0.15 * f64::from(j);
                    if q < 0.6 {
                        self.unit(Unit::Crate, at(s, 0.55), face.n, [1., 1.], fruit[(q / 0.6 * 4.99) as usize]);
                        if q < 0.3 {
                            let p = at(s, 0.5);
                            self.unit(Unit::Crate, [p[0], p[1] + 0.25, p[2]], face.n, [1., 1.], fruit[(q / 0.3 * 4.99) as usize]);
                        }
                    }
                }
                if r < 0.5 {
                    self.unit(Unit::Sacks, at(0.8, 0.6), face.n, [1., 1.], [255; 3]);
                }
            }
            Trade::Dhaba => {
                let table = at(0.3, 0.75);
                self.m.cube([table[0], 0.72, table[2]], [0.9, 0.05, 0.65], paint(Skin::PLANKS, [176, 142, 104]), ALL);
                self.m.cube([table[0], 0.35, table[2]], [0.5, 0.7, 0.36], paint(Skin::METAL, [90, 92, 94]), WALLS);
                let chairs: [Rgb; 3] = [[196, 54, 44], [226, 224, 216], [52, 92, 150]];
                for (j, (s, out, n)) in [(0.08, 0.7, face.u), (0.55, 0.72, [-face.u[0], -face.u[1]]), (0.75, 0.6, face.n)].into_iter().enumerate() {
                    self.unit(Unit::Chair, at(s, out), n, [1., 1.], chairs[(r * 2.99) as usize]);
                    if j == 2 {
                        self.unit(Unit::Gas, at(0.92, 0.35), face.n, [1., 1.], [255; 3]);
                    }
                }
            }
            _ => {
                // Old tyres in piles, some of them painted.
                let rubber = paint(Skin::METAL, [40, 39, 38]);
                for j in 0..2 + (r * 3.) as i32 {
                    let p = at(0.14 + 0.02 * f64::from(j % 2), 0.55);
                    self.m.lathe([p[0], f64::from(j) * 0.2, p[2]], &[[0.2, 0.02], [0.33, 0.], [0.36, 0.1], [0.33, 0.2], [0.2, 0.18], [0.2, 0.05]], 10, rubber);
                }
                if r > 0.4 {
                    let p = at(0.86, 0.4);
                    self.m.drum([p[0], -0.01, p[2]], 0.29, 0.88, 10, paint(Skin::METAL, [66, 92, 128]).gloss(0.3), 1.);
                }
            }
        }
    }
}
