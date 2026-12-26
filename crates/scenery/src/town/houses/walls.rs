//! Walls, storey by storey and bay by bay.
use super::*;
use crate::town::kit::BAY;
use crate::town::mesh::{paint, Paint};
use crate::town::skins::{opening_of, Skin};

/// What fills one bay of one storey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bay {
    Blank,
    Window,
    Door,
    Shutter,
    Shop,
    Flat,
}

impl Works<'_> {
    /// The skin and paint of a storey.
    fn wall_look(&self, storey: i32, side: u8) -> Paint {
        let b = self.b;
        let top = b.home.floors as i32 - 1;
        match self.style() {
            HomeStyle::Timber if storey < top || self.luck(30) < 0.4 => paint(Skin::STONE, shaded([238, 228, 214], 0.86 + self.luck(31) * 0.16)),
            HomeStyle::Timber if self.luck(30) < 0.62 => paint(Skin::PLANKS, b.wood),
            HomeStyle::Timber => paint(Skin::MUD, b.paint),
            HomeStyle::Mud if storey < 0 => paint(Skin::RUBBLE, [214, 204, 188]),
            HomeStyle::Mud => paint(Skin::MUD, b.paint),
            HomeStyle::Brick if side == FRONT && self.luck(32) < 0.45 => paint(Skin::PLASTER, world::PAINTS[(self.luck(33) * 9.) as usize]),
            HomeStyle::Brick => paint(Skin::BRICK, [236, 226, 218]),
            _ if storey <= 0 && b.stone && b.trade == Trade::Home => paint(Skin::RUBBLE, [222, 214, 204]),
            _ if storey < 0 => paint(Skin::CONCRETE, [188, 184, 176]),
            _ if b.paint_number == 10 || b.paint_number == 11 => paint(Skin::CONCRETE, b.paint),
            // Sides that nobody sees from the road stay without paint for years.
            _ if side != FRONT && self.luck(34) < 0.16 => paint(Skin::BRICK, [214, 200, 190]),
            _ if self.luck(35) < 0.045 => paint(Skin::WORN, b.paint),
            _ => paint(Skin::PLASTER, b.paint),
        }
    }

    fn bay_at(&self, face: &Face, storey: i32, k: usize, count: usize, main: bool) -> Bay {
        let b = self.b;
        let r = self.luck(1000 + storey * 97 + k as i32 * 13 + i32::from(face.side) * 7 + i32::from(!main) * 401);
        let front = face.side == FRONT;
        let middle = k == count / 2;
        let style = self.style();
        if style == HomeStyle::Tower {
            return if r < 0.72 { Bay::Flat } else { Bay::Window };
        }
        if storey < 0 {
            // Animals and stores live below the oldest houses, behind few windows.
            return if r < match style { HomeStyle::Timber | HomeStyle::Mud => 0.4, _ => 0.82 } { Bay::Window } else { Bay::Blank };
        }
        if storey == 0 && main && middle && face.side == self.entry && !matches!(b.trade, Trade::Store | Trade::Dhaba | Trade::Workshop) {
            return Bay::Door;
        }
        if front && storey == 0 {
            return match b.trade {
                Trade::Store => if r < 0.62 { Bay::Shop } else { Bay::Shutter },
                Trade::Dhaba => if r < 0.8 { Bay::Shop } else { Bay::Shutter },
                Trade::Workshop => if r < 0.35 { Bay::Shop } else { Bay::Shutter },
                _ if style == HomeStyle::Mud && r > 0.6 => Bay::Blank,
                _ if style == HomeStyle::Timber && r > 0.5 => Bay::Blank,
                _ => Bay::Window,
            };
        }
        let gallery = b.sides & face.side != 0 && b.balcony != world::Balcony::None && main;
        if gallery && (k + storey as usize) % 3 == 1 {
            return Bay::Door;
        }
        let share = match (style, front) {
            (HomeStyle::Mud, true) => 0.85,
            (HomeStyle::Mud, false) => if face.side == BACK { 0.1 } else { 0.4 },
            (HomeStyle::Timber, false) => if storey == 0 { 0.25 } else { 0.55 },
            (_, true) => 0.95,
            (_, false) => if face.side == BACK { 0.5 } else { 0.66 },
        };
        if r < share { Bay::Window } else { Bay::Blank }
    }

    /// How many storeys of a side lie below the ground floor, where the hill falls away. Their feet stand in the hill.
    pub fn sunk(&self, mass: &world::Mass, face: &Face) -> i32 {
        if mass.from > 0 || self.style() == HomeStyle::Tower {
            return 0;
        }
        let clear = (0..=2).map(|k| { let p = face.at(face.long * f64::from(k) / 2., 0., 0.4); -self.under(p[0], p[2]) }).fold(f64::INFINITY, f64::min);
        (((clear + 0.6) / STOREY) as i32).clamp(0, 3)
    }

    /// All walls of one block, with storeys below the ground floor where the hill falls away.
    pub fn walls(&mut self, n: usize) {
        let mass = self.b.masses[n];
        for side in SIDES {
            let face = Face::of(&mass, side);
            let below = self.sunk(&mass, &face);
            for storey in -below..mass.floors as i32 {
                self.storey(n, &face, storey + mass.from as i32);
            }
        }
    }

    fn storey(&mut self, n: usize, face: &Face, storey: i32) {
        let main = n == 0 || self.b.masses[n].from > 0;
        let y0 = level(storey);
        // Upper floors stand out over the street.
        let out = if self.b.jut > 0. && storey > 0 && self.b.masses[0].from == 0 && n == 0 { self.b.jut } else { 0. };
        let mut face = *face;
        match face.side {
            FRONT => face.a[1] += out,
            LEFT => {
                face.a[1] += out;
                face.long += out;
            }
            RIGHT => face.long += out,
            _ => {}
        }
        if out > 0. && storey == 1 && face.side == FRONT {
            let look = paint(Skin::CONCRETE, [190, 186, 178]);
            let [a, b] = [face.at(0., y0, 0.), face.at(face.long, y0, 0.)];
            let [c, d] = [face.at(face.long, y0, -out), face.at(0., y0, -out)];
            self.m.quad_open([d, c, b, a], [0., out / 3., face.long / 3., 0.], look, [0.3, 0.5]);
        }
        let tower = self.style() == HomeStyle::Tower;
        let count = ((face.long / if tower { BAY } else { 2.75 }).round() as usize).max(1);
        let wide = face.long / count as f64;
        for k in 0..count {
            let (s0, s1) = (wide * k as f64, wide * (k + 1) as f64);
            let hidden = [s0 + 0.2, s1 - 0.2].map(|s| {
                let p = face.at(s, 0., 0.25);
                self.within(n, p[0], p[2], storey)
            });
            if hidden == [true; 2] {
                continue;
            }
            let bay = if hidden[0] || hidden[1] || wide < 1.9 { Bay::Blank } else { self.bay_at(&face, storey, k, count, main) };
            self.bay(&face, [s0, s1], y0, bay, storey, k);
        }
        self.bands(&face, storey, y0);
    }

    fn bay(&mut self, face: &Face, [s0, s1]: [f64; 2], y0: f64, bay: Bay, storey: i32, k: usize) {
        let look = self.wall_look(storey, face.side);
        let y1 = y0 + STOREY;
        let wide = s1 - s0;
        // Damp soil darkens the foot of a wall, and eaves its top.
        let top = self.b.home.floors as i32 - 1;
        let low = if storey <= 0 { 0.72 } else { 0.95 };
        let high = if storey == top { 0.7 } else if self.b.balcony != world::Balcony::None && self.b.sides & face.side != 0 { 0.62 } else { 0.95 };
        let open = |y: f64| low + (high - low) * ((y - y0) / STOREY);
        let uv = |s: f64, y: f64| [s / 3., 1. - (y - y0) / STOREY];
        let sheet = |w: &mut Self, a: [f64; 2], b: [f64; 2]| {
            if b[0] - a[0] > 1e-3 && b[1] - a[1] > 1e-3 {
                let ([u0, v0], [u1, v1]) = (uv(a[0], a[1]), uv(b[0], b[1]));
                w.m.quad_open(face.rect([a[0], b[0]], [a[1], b[1]], 0.), [u0, v0, u1, v1], look, [open(a[1]), open(b[1])]);
            }
        };
        let old = matches!(self.style(), HomeStyle::Timber) || self.modern() && self.luck(36) < 0.3;
        let (skin, unit) = match bay {
            Bay::Blank => return sheet(self, [s0, y0], [s1, y1]),
            Bay::Window => match self.style() {
                HomeStyle::Mud => (Skin::WINDOW_SPITI, Unit::WindowSpiti),
                HomeStyle::Brick => (Skin::WINDOW_BRICK, Unit::WindowBrick),
                _ if old => (Skin::WINDOW_WOOD, Unit::WindowWood),
                _ => (Skin::WINDOW_MODERN, Unit::WindowModern),
            },
            Bay::Door if self.modern() && self.luck(37) < 0.5 => (Skin::DOOR_METAL, Unit::DoorMetal),
            Bay::Door => (Skin::DOOR, Unit::Door),
            Bay::Shutter => (Skin::SHUTTER, Unit::Shutter),
            Bay::Shop => (Skin::SHOP, Unit::Shop),
            Bay::Flat => (Skin::FLAT, Unit::Flat),
        };
        let r = self.luck(5000 + storey * 31 + k as i32 * 7 + i32::from(face.side) * 211);
        let luck = if self.dark { 255 } else { (r * 254.) as u8 };
        let o = opening_of(skin).expect("units fill openings");
        if !self.near {
            // The painted bay already has a plastered wall. On other walls only the window itself is laid over it.
            self.m.loose = luck;
            if look.skin == Skin::PLASTER {
                self.m.quad_open(face.rect([s0, s1], [y0, y1], 0.), [0., 1., 1., 0.], Paint { skin, ..look }, [low, high]);
            } else {
                self.m.loose = 0;
                sheet(self, [s0, y0], [s1, y1]);
                self.m.loose = luck;
                let (mx, low_, high_) = (0.045, (o.low - 0.03).max(0.), (o.high + 0.05).min(1.));
                let (l, r) = (o.left - mx, o.right + mx);
                self.m.quad_open(face.rect([s0 + l.max(0.) * wide, s0 + r.min(1.) * wide], [y0 + low_ * STOREY, y0 + high_ * STOREY], 0.03), [l.max(0.), 1. - low_, r.min(1.), 1. - high_], Paint { skin, ..look }, [0.9, 0.8]);
            }
            self.m.loose = 0;
            return;
        }
        let (l, r) = (s0 + o.left * wide, s0 + o.right * wide);
        let (b, t) = (y0 + o.low * STOREY, y0 + o.high * STOREY);
        sheet(self, [s0, y0], [l, y1]);
        sheet(self, [r, y0], [s1, y1]);
        sheet(self, [l, y0], [r, b]);
        sheet(self, [l, t], [r, y1]);
        let tint = if look.skin == Skin::PLASTER || look.skin == Skin::MUD { look.tint } else { [196, 190, 180] };
        self.lit_unit(unit, face.at((l + r) / 2., b, 0.), face.n, [wide / BAY, 1.], tint, luck);
        if bay == Bay::Window && self.modern() && self.luck(38) < 0.6 {
            self.unit(Unit::Shade, face.at((l + r) / 2., t + 0.12, 0.), face.n, [1., 1.], shaded(self.b.paint, 0.92));
        }
        if self.modern() && face.side != FRONT && self.luck(6000 + storey * 5 + k as i32 + i32::from(face.side) * 3) < 0.1 {
            self.unit(Unit::AirCon, face.at(s0 + 0.5, y0 + 0.3, 0.), face.n, [1., 1.], [230; 3]);
        }
    }

    /// Edges of floors, painted bands and the stone foot of mud walls.
    fn bands(&mut self, face: &Face, storey: i32, y0: f64) {
        let long = face.long;
        let mut band = |y: f64, tall: f64, out: f64, look: Paint| {
            let q = face.rect([-out, long + out], [y, y + tall], out);
            self.m.quad(q, [0., tall / 3., long / 3., 0.], look);
            let [a, b] = [face.at(-out, y + tall, out), face.at(long + out, y + tall, out)];
            self.m.quad([a, b, face.at(long + out, y + tall, 0.), face.at(-out, y + tall, 0.)], [0., 0.03, long / 3., 0.], look);
            self.m.quad_open([face.at(-out, y, 0.), face.at(long + out, y, 0.), face.at(long + out, y, out), face.at(-out, y, out)], [0., 0.03, long / 3., 0.], look, [0.4, 0.5]);
        };
        let b = self.b;
        match b.home.style {
            HomeStyle::Concrete | HomeStyle::Tin | HomeStyle::Tower if storey > 0 => {
                let tint = if hash2(b.home.seed, 39, 977) < 0.5 { b.trim } else { shaded(b.paint, 0.84) };
                band(y0 - 0.12, 0.24, 0.06, paint(Skin::CONCRETE, tint));
            }
            HomeStyle::Brick if storey > 0 => band(y0 - 0.1, 0.2, 0.03, paint(Skin::CONCRETE, [198, 192, 182])),
            HomeStyle::Mud if storey == 0 => band(-0.05, 0.75, 0.07, paint(Skin::RUBBLE, [214, 204, 188])),
            HomeStyle::Timber if storey > 0 => band(y0 - 0.14, 0.26, 0.08, paint(Skin::PLANKS, b.wood)),
            _ => {}
        }
    }
}
