//! Puts buildings together from their plans. Walls, roofs, balconies, shops and whatever holds a house to its hill are parts of
//! their own, and the rules of the region choose among them.
//!
//! Each building comes in two versions. Close by, walls have real openings with the units of the kit in them. Farther away
//! the same walls carry painted windows, and there are no units.
mod fronts;
mod grounds;
mod roofs;
pub mod streets;
mod walls;

use super::kit::{Piece, Unit};
use super::mesh::{MeshMaker, Rgb, V3};
use world::{hash2, Building, Home, HomeStyle, Mass, Trade, STOREY};

/// How fine a building is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finish {
    /// With real openings and units of the kit.
    Near,
    /// With painted ones.
    Middle,
}

/// Height of the ground at a place in the world.
pub type Ground<'a> = &'a dyn Fn(f64, f64) -> f64;

const FRONT: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 4;
const BACK: u8 = 8;

/// One building at work.
struct Works<'a> {
    b: &'a Building,
    m: &'a mut MeshMaker,
    pieces: &'a mut Vec<Piece>,
    ground: Ground<'a>,
    near: bool,
    /// Nobody is at home tonight.
    dark: bool,
    /// The side with the front door. On a steep slope people enter from beside or behind the house.
    entry: u8,
}

/// Builds one house. `corner` is the corner of its patch, and `number` tells it apart from the others there.
pub fn build(b: &Building, corner: [f64; 2], number: u8, finish: Finish, ground: Ground, m: &mut MeshMaker, pieces: &mut Vec<Piece>) {
    let h = &b.home;
    m.begin(h.x - corner[0], h.y, h.z - corner[1], h.hx, h.hz, number);
    m.loose = 0;
    let mut w = Works { b, m, pieces, ground, near: finish == Finish::Near, dark: hash2(h.seed, 90, 977) < 0.16 && b.trade == Trade::Home, entry: FRONT };
    w.entry = w.find_entry();
    for n in 0..b.masses.len() {
        w.walls(n);
        w.roof(n);
    }
    w.balconies();
    w.footing();
    w.front();
    w.extras();
}

impl Works<'_> {
    fn luck(&self, salt: i32) -> f64 {
        hash2(self.b.home.seed, salt, 977)
    }
    fn home(&self) -> &Home {
        &self.b.home
    }
    fn style(&self) -> HomeStyle {
        self.b.home.style
    }
    fn modern(&self) -> bool {
        matches!(self.style(), HomeStyle::Concrete | HomeStyle::Tin)
    }

    /// Height of the ground under a place on the plot, above the ground floor.
    fn under(&self, x: f64, z: f64) -> f64 {
        let (x, z) = self.b.world(x, z);
        (self.ground)(x, z) - self.b.home.y
    }

    fn find_entry(&self) -> u8 {
        if self.b.terrace.is_some() || Building::in_row(self.home()) || self.style() == HomeStyle::Tower {
            return FRONT;
        }
        let level = |side: u8| {
            let f = Face::of(&self.b.masses[0], side);
            let p = f.at(f.long / 2., 0., 0.9);
            if self.within(0, p[0], p[2], 0) { 99. } else { self.under(p[0], p[2]).abs() }
        };
        if level(FRONT) < 1.5 {
            return FRONT;
        }
        SIDES.into_iter().min_by(|a, b| level(*a).total_cmp(&level(*b))).unwrap_or(FRONT)
    }

    /// Whether a place on the plot lies within another block of the building at that height.
    fn within(&self, but: usize, x: f64, z: f64, storey: i32) -> bool {
        self.b.masses.iter().enumerate().any(|(n, m)| n != but && x > m.x0 && x < m.x1 && z > m.z0 && z < m.z1 && storey >= if m.from == 0 { -9 } else { m.from as i32 } && storey < (m.from + m.floors) as i32)
    }

    /// Adds a unit of the kit whose front looks along `n`. Farther away there are none.
    fn unit(&mut self, unit: Unit, at: V3, n: [f64; 2], stretch: [f64; 2], tint: Rgb) {
        self.lit_unit(unit, at, n, stretch, tint, 255);
    }

    fn lit_unit(&mut self, unit: Unit, at: V3, n: [f64; 2], stretch: [f64; 2], tint: Rgb, luck: u8) {
        if self.near {
            let to = self.m.turn([n[0], 0., n[1]]);
            self.pieces.push(Piece::new(unit, self.m.place(at), (to[0], to[2]), stretch, 0., tint, luck));
        }
    }
}

/// One side of a block, from its left end to its right one as somebody outside sees it.
#[derive(Clone, Copy, Debug)]
struct Face {
    a: [f64; 2],
    /// Unit directions along it and out of it.
    u: [f64; 2],
    n: [f64; 2],
    long: f64,
    side: u8,
}

impl Face {
    fn of(m: &Mass, side: u8) -> Self {
        let (a, u, long) = match side {
            FRONT => ([m.x0, m.z1], [1., 0.], m.wide()),
            LEFT => ([m.x1, m.z1], [0., -1.], m.deep()),
            BACK => ([m.x1, m.z0], [-1., 0.], m.wide()),
            _ => ([m.x0, m.z0], [0., 1.], m.deep()),
        };
        Self { a, u, n: [-u[1], u[0]], long, side }
    }
    /// A place `s` metres along it, `y` up and `out` metres in front.
    fn at(&self, s: f64, y: f64, out: f64) -> V3 {
        [self.a[0] + self.u[0] * s + self.n[0] * out, y, self.a[1] + self.u[1] * s + self.n[1] * out]
    }
    fn rect(&self, [s0, s1]: [f64; 2], [y0, y1]: [f64; 2], out: f64) -> [V3; 4] {
        [self.at(s0, y0, out), self.at(s1, y0, out), self.at(s1, y1, out), self.at(s0, y1, out)]
    }
}

const SIDES: [u8; 4] = [FRONT, LEFT, BACK, RIGHT];

fn shaded(c: Rgb, k: f64) -> Rgb {
    c.map(|v| (f64::from(v) * k).clamp(0., 255.) as u8)
}

fn level(storey: i32) -> f64 {
    f64::from(storey) * STOREY
}

#[cfg(test)]
mod tests;
