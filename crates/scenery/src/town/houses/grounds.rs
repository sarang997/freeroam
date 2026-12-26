//! What ties a house to its hill: foundations, terraces and steps, and the things that gather around it.
use super::*;
use crate::town::mesh::{paint, side::*, Paint};
use crate::town::skins::Skin;

/// Metres that walls go on below the ground.
const ROOTS: f64 = 0.7;

impl Works<'_> {
    fn masonry(&self) -> Paint {
        match self.style() {
            HomeStyle::Timber | HomeStyle::Mud => paint(Skin::RUBBLE, [206, 198, 186]),
            HomeStyle::Brick => paint(Skin::BRICK, [206, 192, 182]),
            _ if self.luck(160) < 0.6 => paint(Skin::RUBBLE, [214, 208, 198]),
            _ => paint(Skin::CONCRETE, [178, 174, 166]),
        }
    }

    /// Walls from the ground floor down to the hill.
    pub fn footing(&mut self) {
        let look = self.masonry();
        for n in 0..self.b.masses.len() {
            let mass = self.b.masses[n];
            if mass.from > 0 {
                continue;
            }
            for side in SIDES {
                let face = Face::of(&mass, side);
                // Storeys that reach down the hill have walls of their own.
                let start = -f64::from(self.sunk(&mass, &face)) * STOREY;
                let count = (face.long / 2.6).ceil() as usize;
                let step = face.long / count as f64;
                for k in 0..count {
                    let s = [step * k as f64, step * (k + 1) as f64];
                    let low = s.map(|s| {
                        let p = face.at(s, 0., 0.15);
                        self.under(p[0], p[2])
                    });
                    let foot = low[0].min(low[1]) - ROOTS;
                    if foot >= start {
                        continue;
                    }
                    // Earth keeps the lower courses dark. Each step down stands a little farther out.
                    let mut top = start;
                    let mut out = 0.05;
                    while top > foot {
                        let y = if foot < top - 2.4 { top - 1.7 } else { foot };
                        let q = [face.at(s[0], y, out), face.at(s[1], y, out), face.at(s[1], top, out), face.at(s[0], top, out)];
                        self.m.quad_open(q, [s[0] / 3., -y / 3., s[1] / 3., -top / 3.], look, [if y <= foot { 0.55 } else { 0.85 }, 0.95]);
                        let shelf = [face.at(s[0], top, out), face.at(s[1], top, out), face.at(s[1], top, 0.), face.at(s[0], top, 0.)];
                        self.m.quad(shelf, [0., 0.05, step / 3., 0.], look);
                        top = y;
                        out += 0.09;
                    }
                }
            }
        }
        self.terrace();
    }

    /// A levelled yard in front of the house, with steps down to the slope.
    fn terrace(&mut self) {
        let b = self.b;
        let front = b.home.deep / 2.;
        let Some(t) = b.terrace else { return self.doorstep() };
        let look = paint(Skin::RUBBLE, [200, 192, 178]);
        let (x0, x1, z1) = (t.x0, t.x1, front + t.deep);
        let y = -0.06;
        let mass = Mass { x0, x1, z0: front, z1, from: 0, floors: 1, roof: world::Roof::Flat, along: true };
        let paving = if self.modern() { paint(Skin::CONCRETE, [186, 180, 168]) } else { paint(Skin::RUBBLE, [186, 174, 156]) };
        // Where the front stands back from the plot, the yard goes on up to the wall.
        self.m.quad_open([[x0, y, z1], [x1, y, z1], [x1, y, front - 1.6], [x0, y, front - 1.6]], [0., (t.deep + 1.6) / 3., (x1 - x0) / 3., 0.], paving, [0.95, 0.7]);
        for side in [FRONT, LEFT, RIGHT] {
            let face = Face::of(&mass, side);
            let count = (face.long / 2.4).ceil() as usize;
            let step = face.long / count as f64;
            for k in 0..count {
                let s = [step * k as f64, step * (k + 1) as f64];
                let foot = s.map(|s| { let p = face.at(s, 0., 0.2); self.under(p[0], p[2]) }).into_iter().fold(y, f64::min) - ROOTS;
                // It leans into the hill.
                let lean = (y - foot) * 0.08;
                self.m.quad_open([face.at(s[0], foot, lean), face.at(s[1], foot, lean), face.at(s[1], y, 0.), face.at(s[0], y, 0.)], [s[0] / 3., (y - foot) / 3., s[1] / 3., 0.], look, [0.55, 0.95]);
            }
        }
        // A low wall along the drop.
        if t.tall > 0.7 {
            let wall = if self.modern() && self.luck(161) < 0.5 { None } else { Some(look) };
            let long = x1 - x0;
            match wall {
                Some(look) => self.m.cube([(x0 + x1) / 2., y + 0.24, z1 - 0.17], [long, 0.48, 0.34], look, OPEN),
                None if self.near => {
                    let count = long.round();
                    for k in 0..count as i32 {
                        self.unit(Unit::RailIron, [x0 + long * (f64::from(k) + 0.5) / count, y, z1 - 0.06], [0., 1.], [long / count, 0.95], b.trim);
                    }
                }
                None => self.m.quad_both([[x0, y, z1 - 0.06], [x1, y, z1 - 0.06], [x1, y + 0.9, z1 - 0.06], [x0, y + 0.9, z1 - 0.06]], paint(Skin::RAIL_IRON, b.trim)),
            }
        }
        // Steps lead down along the slope.
        let edge = if t.steps > 0. { x1 } else { x0 };
        let z = z1 - 0.75;
        self.steps([edge, z], [t.steps, 0.], y, 1.15);
    }

    /// Steps from a place at height `y` down to the ground.
    fn steps(&mut self, [x, z]: [f64; 2], d: [f64; 2], y: f64, wide: f64) {
        let look = paint(Skin::RUBBLE, [210, 202, 188]);
        let (rise, run) = (0.2, 0.3);
        // Farther away a few larger steps do.
        let by = if self.near { 1. } else { 3. };
        for k in 0..24 {
            let k = f64::from(k);
            let top = y - (k + 1.) * rise * by;
            let along = (k + 0.5) * run * by;
            let (px, pz) = (x + d[0] * along, z + d[1] * along);
            let ground = self.under(px, pz);
            if top < ground - 0.02 || k * by > 26. {
                return;
            }
            let foot = ground - ROOTS;
            let size = if d[0].abs() > 0.5 { [run * by, top - foot, wide] } else { [wide, top - foot, run * by] };
            self.m.box_open([px, (top + foot) / 2., pz], size, look, OPEN, 3., [0.6, 0.9]);
        }
    }

    /// Without a yard, steps go straight down from the door.
    fn doorstep(&mut self) {
        if world::Building::in_row(self.home()) || self.style() == HomeStyle::Tower {
            return;
        }
        // A landing at the door. Where the ground is lower, steps go along the wall.
        let face = Face::of(&self.b.masses[0], self.entry);
        let s = face.long / 2.;
        let p = face.at(s, 0., 0.55);
        let low = self.under(p[0], p[2]).min(0.) - ROOTS;
        let across = face.n[0].abs() > 0.5;
        let size = |along: f64, out: f64| if across { [out, -low - 0.02, along] } else { [along, -low - 0.02, out] };
        self.m.box_open([p[0], low / 2. - 0.01, p[2]], size(1.7, 1.1), self.masonry(), OPEN, 3., [0.6, 0.9]);
        if low < -ROOTS - 0.25 {
            let end = |k: f64| face.at(s + k * 0.85, 0., 0.6);
            let deep = |k: f64| { let q = face.at(s + k * 2.5, 0., 0.6); self.under(q[0], q[2]) };
            // Toward the side where the hill is higher.
            let k = if deep(1.) > deep(-1.) { 1. } else { -1. };
            let q = end(k);
            self.steps([q[0], q[2]], [face.u[0] * k, face.u[1] * k], -0.02, 1.0);
        }
    }

    /// Firewood, pipes, meters and chimneys.
    pub fn extras(&mut self) {
        let b = self.b;
        let mass = b.masses[0];
        let top = mass.top();
        let side = Face::of(&mass, if self.luck(170) < 0.5 { LEFT } else { RIGHT });
        let real = b.home.y * 5.;
        if self.near {
            if self.modern() {
                // Pipes come down beside a corner.
                for (k, s) in [0.35, 0.55].into_iter().enumerate() {
                    if self.luck(171 + k as i32) < 0.75 {
                        self.unit(Unit::Pipe, side.at(s, -0.4, 0.), side.n, [1., top + 0.3], [[210, 208, 200], [150, 96, 74]][k]);
                    }
                }
            }
            if self.style() != HomeStyle::Tower {
                self.unit(Unit::Meter, side.at((side.long - 0.6).max(0.4), 1.3, 0.), side.n, [1., 1.], [255; 3]);
            }
        }
        // Wood is stacked against the wall for the winter.
        if real > 1300. && self.luck(173) < 0.6 && b.sides & side.side == 0 {
            let long = 1.6 + self.luck(174) * 1.6;
            let s = side.long * 0.6;
            let p = side.at(s, 0., 0.4);
            let ground = self.under(p[0], p[2]);
            if ground > -1.4 {
                let foot = ground.min(0.) - 0.3;
                let tall = 1.25 - foot;
                let at = side.at(s, foot + tall / 2., 0.32);
                self.m.box_open(at, [0.62, tall, long], paint(Skin::LOGS, [214, 200, 184]), OPEN, 3., [0.6, 0.9]);
            }
        }
        // Smoke leaves through a pipe with a hat.
        if real > 1300. && self.luck(175) < 0.7 && self.style() != HomeStyle::Tower {
            let (x, z) = (mass.x0 + mass.wide() * (0.3 + 0.4 * self.luck(176)), mass.z0 + mass.deep() * 0.3);
            let y = top + if mass.roof == world::Roof::Flat { 0. } else { mass.rise(b.pitch) * 0.4 };
            let high = if mass.roof == world::Roof::Flat { 1.3 } else { mass.rise(b.pitch) * 0.6 + 0.7 };
            if !self.within(0, x, z, (mass.from + mass.floors) as i32) {
                let steel = paint(Skin::METAL, [112, 104, 98]);
                self.m.cube([x, y + high / 2., z], [0.15, high, 0.15], steel, WALLS);
                self.m.cube([x, y + high + 0.08, z], [0.34, 0.05, 0.34], steel, ALL);
            }
        }
    }
}
