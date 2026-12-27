//! Paints the walls, windows, doors, shop fronts, boards and roofs of every building. All of it is made up here.
use super::sheet::*;
use crate::mesh::Picture;
use crate::signs::canvas::{Align, Canvas, Weight};
use rayon::prelude::*;

pub const SKIN_SIDE: usize = SIDE;

/// One layer of both pictures each. Walls cover a storey and a bay, and repeat.
#[allow(non_snake_case)]
pub mod Skin {
    pub const PLASTER: u32 = 0;
    pub const BRICK: u32 = 1;
    /// Dry stone laced with beams.
    pub const STONE: u32 = 2;
    pub const CONCRETE: u32 = 3;
    /// Corrugated sheet. The folds run along v.
    pub const TIN: u32 = 4;
    pub const SLATE: u32 = 5;
    /// Boards that run along v.
    pub const PLANKS: u32 = 6;
    pub const MUD: u32 = 7;
    pub const WINDOW_MODERN: u32 = 8;
    pub const WINDOW_WOOD: u32 = 9;
    pub const WINDOW_SPITI: u32 = 10;
    pub const WINDOW_KULLU: u32 = 11;
    pub const DOOR: u32 = 12;
    pub const DOOR_METAL: u32 = 13;
    pub const SHUTTER: u32 = 14;
    pub const SHOP: u32 = 15;
    pub const FLAT: u32 = 16;
    pub const WINDOW_BRICK: u32 = 17;
    pub const RAIL_IRON: u32 = 18;
    pub const RAIL_WOOD: u32 = 19;
    pub const BRUSH: u32 = 20;
    /// Four boards each, one above the other.
    pub const SIGNS: u32 = 21;
    pub const SIGNS_TWO: u32 = 22;
    pub const ROOF: u32 = 23;
    pub const BANDS: u32 = 24;
    pub const RUBBLE: u32 = 25;
    /// Plaster that has come off in places, with bricks behind it.
    pub const WORN: u32 = 26;
    /// Smooth sheet and castings.
    pub const METAL: u32 = 27;
    pub const CLOTH: u32 = 28;
    /// Cloth in stripes, every other one white.
    pub const AWNING: u32 = 29;
    /// Three shelves of goods to a metre and a half.
    pub const GOODS: u32 = 30;
    /// Panels of carved cedar, half a metre each.
    pub const CARVED: u32 = 31;
    pub const GLASS: u32 = 32;
    /// Slats of a rolling shutter, lying across v.
    pub const SLATS: u32 = 33;
    /// Ends of split logs.
    pub const LOGS: u32 = 34;
    pub const SIGNS_THREE: u32 = 35;
    pub const SIGNS_FOUR: u32 = 36;
    pub const SIGNS_FIVE: u32 = 37;
    pub const SIGNS_SIX: u32 = 38;
    /// Prayer flags, one of the five colours after another.
    pub const FLAGS: u32 = 39;
    /// The boards of dhabas on the open road.
    pub const SIGNS_SEVEN: u32 = 40;
}
pub const SKINS: usize = 41;
/// Skins whose fourth channel cuts holes. In the others it tells painted wall (255), fittings (128) and glass (0) apart.
pub const CUT_FROM: u32 = Skin::RAIL_IRON;
pub const CUT_TO: u32 = Skin::BRUSH;

/// The skin and the row of a numbered board.
pub fn board_at(n: usize) -> (u32, f64) {
    const LAYERS: [u32; 7] = [Skin::SIGNS, Skin::SIGNS_TWO, Skin::SIGNS_THREE, Skin::SIGNS_FOUR, Skin::SIGNS_FIVE, Skin::SIGNS_SIX, Skin::SIGNS_SEVEN];
    (LAYERS[n / 4 % 7], (n % 4) as f64 * 0.25)
}

/// Where the opening of a window or door lies in its bay and storey, as shares of them: left, right, and from its lower
/// edge to its upper one. The painted walls and the real openings agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub left: f64,
    pub right: f64,
    pub low: f64,
    pub high: f64,
}

const fn opening(x: f64, y: f64, w: f64, h: f64) -> Opening {
    let s = SIDE as f64;
    Opening { left: x / s, right: (x + w) / s, low: (s - y - h) / s, high: (s - y) / s }
}

/// The opening in a skin, where it has one.
pub const fn opening_of(skin: u32) -> Option<Opening> {
    Some(match skin {
        Skin::WINDOW_MODERN => opening(126., 128., 260., 218.),
        Skin::WINDOW_WOOD => opening(146., 122., 220., 236.),
        Skin::WINDOW_SPITI => opening(184., 176., 144., 190.),
        Skin::WINDOW_BRICK => opening(164., 146., 184., 200.),
        Skin::DOOR => opening(166., 104., 180., 408.),
        Skin::DOOR_METAL => opening(120., 116., 272., 396.),
        Skin::SHUTTER | Skin::SHOP => opening(22., 116., 468., 396.),
        Skin::FLAT => opening(60., 70., 392., 300.),
        _ => return None,
    })
}

impl Opening {
    fn area(self) -> Area {
        let s = SIDE as f64;
        Area((self.left * s) as f32, ((1. - self.high) * s) as f32, ((self.right - self.left) * s) as f32, ((self.high - self.low) * s) as f32)
    }
}

fn area_of(skin: u32) -> Area {
    opening_of(skin).map_or(Area(0., 0., 1., 1.), Opening::area)
}

const S: usize = SIDE;
const FULL: f32 = SIDE as f32;

/// Lime plaster that was trowelled by hand and washed by many summers of rain.
fn plaster(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xf0ede7, WALL, 0., 0.9));
    let (stain, trowel, fine) = (clouds(3, 3, 4, seed), clouds(9, 14, 4, seed + 40), clouds(64, 64, 2, seed + 80));
    let runs = clouds(48, 3, 2, seed + 120);
    s.each(|x, y, d| {
        let k = y * S + x;
        let damp = step(0.06, 0.42, stain[k]) * 0.16 + step(0.1, 0.5, runs[k]) * 0.07;
        d.tone = mix(dim(d.tone, 1. + trowel[k] * 0.055 + fine[k] * 0.03), tone(0x8f8371), damp);
        d.high = trowel[k] * 3.2 + fine[k] * 0.8;
        d.rough = 0.88 + trowel[k] * 0.1 + damp * 0.3;
    });
    cracks(&mut s, seed, 0.35);
    s.grit(0.03, 0.35);
    s
}

/// Hairlines that wander over a wall, in some places only.
fn cracks(s: &mut Sheet, seed: u32, strength: f32) {
    let (cells, bend, there) = (stones(4, 4, 1., seed + 7), clouds(10, 10, 3, seed + 9), clouds(3, 3, 2, seed + 11));
    s.each(|x, y, d| {
        let push = bend[y * S + x] * 26.;
        let k = ((y as f32 + push) as i32).rem_euclid(S as i32) as usize * S + ((x as f32 - push) as i32).rem_euclid(S as i32) as usize;
        let line = (1. - cells[k].joint / 0.011).max(0.) * step(0.04, 0.3, there[y * S + x]) * strength;
        d.tone = dim(d.tone, 1. - line * 0.7);
        d.high -= line * 2.5;
    });
}

/// Rows of bricks, set off by half a brick from one row to the next.
fn brick_at(x: usize, y: usize, rows: f32, across: f32) -> (u32, f32) {
    let t = y as f32 / FULL * rows;
    let row = t as u32;
    let u = x as f32 / FULL * across + if row % 2 == 1 { 0.5 } else { 0. };
    let (bw, bh) = (FULL / across, FULL / rows);
    let (fx, fy) = (u.fract() * bw, t.fract() * bh);
    // Texels to the nearest joint.
    let edge = fx.min(bw - fx).min(fy).min(bh - fy);
    (row * 64 + (u as u32) % across as u32, edge)
}

const BRICKS: [u32; 6] = [0xa5553a, 0x9a4c34, 0xb0613f, 0x934a36, 0xa85a45, 0x8b4433];

fn brick_dot(d: &mut Dot, x: usize, y: usize, fine: f32, rough: f32) {
    let (id, edge) = brick_at(x, y, 36., 13.);
    let clay = dim(tone(BRICKS[(luck(id, 1) * 6.) as usize % 6]), 0.9 + luck(id, 2) * 0.24 + fine * 0.16);
    let face = step(0.7, 2.6, edge + fine * 1.6);
    d.tone = mix(dim(tone(0xa79c8b), 1. + fine * 0.14), clay, face);
    d.high = -7. + face * (7. + (luck(id, 3) - 0.5) * 2.4) + rough * 1.4;
    d.kind = FITTING;
    d.rough = 0.92;
}

fn brick(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xa79c8b, FITTING, 0., 0.92));
    let (stain, fine, pores) = (clouds(3, 3, 4, seed), clouds(90, 90, 2, seed + 30), clouds(150, 150, 2, seed + 60));
    s.each(|x, y, d| {
        let k = y * S + x;
        brick_dot(d, x, y, fine[k], pores[k]);
        d.tone = mix(d.tone, tone(0x4c3c2c), step(0.05, 0.5, stain[k]) * 0.4);
        // Salt blooms on the lower rows.
        d.tone = mix(d.tone, tone(0xcfc5b6), step(0.12, 0.5, -stain[k]) * 0.3);
    });
    s.grit(0.07, 0.8);
    s
}

/// Plaster that lets go, and the bricks behind it.
fn worn(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let (gone, edge, fine, pores) = (clouds(3, 3, 4, seed + 200), clouds(30, 30, 3, seed + 230), clouds(90, 90, 2, seed + 30), clouds(150, 150, 2, seed + 60));
    s.each(|x, y, d| {
        let k = y * S + x;
        let off = gone[k] + edge[k] * 0.1;
        let open = step(0.215, 0.232, off);
        let was = *d;
        // The coat below the paint shows around each hole.
        let bare = step(0.17, 0.2, off);
        d.tone = mix(d.tone, dim(tone(0xb5aa98), 1. + edge[k] * 0.2), bare);
        d.kind += (FITTING - d.kind) * bare;
        d.high -= bare * 1.5;
        if open > 0. {
            let mut b = *d;
            brick_dot(&mut b, x, y, fine[k], pores[k]);
            d.tone = mix(d.tone, dim(b.tone, 0.92), open);
            d.high = was.high * (1. - open) + (b.high - 16.) * open;
            d.shade *= 1. - 0.25 * open;
        }
    });
    s
}

/// Grain of a board that runs down the sheet: growth rings drawn out along it, and a knot here and there.
struct Grain {
    long: Vec<f32>,
    fine: Vec<f32>,
}

impl Grain {
    fn new(seed: u32) -> Self {
        Self { long: clouds(40, 3, 3, seed + 300), fine: clouds(200, 14, 2, seed + 330) }
    }
    /// From -1 to 1. `flat` boards lie across the sheet.
    fn at(&self, x: usize, y: usize, flat: bool, id: u32) -> f32 {
        let (x, y) = if flat { (y, x) } else { (x, y) };
        let k = (y + (luck(id, 21) * FULL) as usize) % S * S + (x + (luck(id, 22) * FULL) as usize) % S;
        let ring = (self.long[k] * 44.).sin();
        (ring * 0.55 + self.fine[k] * 1.5).clamp(-1., 1.)
    }
}

/// Upright boards that take a colour.
fn planks(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xb8ab9c, WALL, 0., 0.78));
    let (grain, stain) = (Grain::new(seed), clouds(4, 3, 3, seed));
    let n = 12.;
    s.each(|x, y, d| {
        let k = y * S + x;
        let t = x as f32 / FULL * n;
        let (id, across) = (t as u32, t.fract());
        let g = grain.at(x, y, false, id);
        let edge = across.min(1. - across) * FULL / n;
        let v = 0.62 + luck(id, 1) * 0.2;
        d.tone = dim([v, v * 0.94, v * 0.87], 1. + g * 0.17);
        d.tone = mix(d.tone, tone(0x4e463c), step(0.02, 0.45, stain[k]) * 0.35);
        let gap = 1. - step(0.6, 2.4, edge);
        d.tone = dim(d.tone, 1. - gap * 0.75);
        d.high = g * 0.7 - gap * 12. + (luck(id, 2) - 0.5) * 4.;
        d.rough = 0.74 + g * 0.1;
        // Nails in two rows.
        let row = (y as f32 / FULL * 2.).fract() * FULL / 2.;
        let nail = ((across - 0.22).abs().min((across - 0.78).abs()) * FULL / n).hypot(row - 20.);
        if nail < 1.8 {
            d.tone = tone(0x3a332c);
            d.high += 1.;
        }
    });
    s.grit(0.05, 0.3);
    s
}

/// A beam or board with grain, laid over whatever is there.
fn timber(s: &mut Sheet, grain: &Grain, area: Area, hex: u32, high: f32, flat: bool, id: u32) {
    let Area(x0, y0, w, h) = area;
    s.within(area, |x, y, d| {
        let g = grain.at((x + x0) as usize % S, (y + y0) as usize % S, flat, id);
        let edge = if flat { y.min(h - y) } else { x.min(w - x) };
        let round = (1. - (edge / 2.5).min(1.)).powi(2);
        d.tone = dim(tone(hex), 1. + g * 0.2 + (luck(id, 5) - 0.5) * 0.16 - round * 0.25);
        (d.kind, d.rough) = (FITTING, 0.76);
        d.high = high + g * 0.8 - round * 5.;
    });
}

/// Dry stone between beams, as the old houses of Kullu were built to ride out earthquakes.
fn stone(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x35302a, FITTING, -26., 0.95));
    let (fine, rough, grain) = (clouds(80, 80, 3, seed), clouds(26, 26, 3, seed + 20), Grain::new(seed));
    let moss = clouds(5, 5, 4, seed + 50);
    let row = FULL / 16.;
    for r in 0..16_u32 {
        let y = r as f32 * row;
        if r % 4 == 3 {
            continue;
        }
        // Three thin courses of flat stones between two beams.
        let mut x = -s.between(0., 60.);
        let end = x + FULL;
        while x < end - 24. {
            let mut w = s.between(26., 74.);
            if x + w > end - 24. {
                w = end - x;
            }
            let (v, warm) = (s.between(0.4, 0.66), s.between(0., 1.));
            let (top, low, stands) = (s.between(0., 2.6), s.between(0.4, 2.4), s.between(-5., 4.));
            let colour = mix([v, v * 0.97, v * 0.92], [v * 1.02, v * 0.93, v * 0.8], warm);
            let area = Area(x + 0.8, y + top, w - 1.6, row - low - top);
            let (x0, y0) = (area.0, area.1);
            s.within(area, |dx, dy, d| {
                let k = ((dy + y0) as i32).rem_euclid(S as i32) as usize * S + ((dx + x0) as i32).rem_euclid(S as i32) as usize;
                let edge = dx.min(area.2 - dx).min(dy).min(area.3 - dy) + rough[k] * 5.;
                if edge < 0.4 {
                    return;
                }
                let round = (1. - (edge / 5.).min(1.)).powi(2);
                d.tone = mix(dim(colour, 1. + rough[k] * 0.3 + fine[k] * 0.22 - round * 0.2), tone(0x5f6038), step(0.1, 0.45, moss[k]) * 0.35);
                d.high = stands - round * 9. + rough[k] * 7. + fine[k] * 3.;
                d.rough = 0.9;
            });
            x += w;
        }
    }
    // Beams run through the wall in pairs, and short ties show their ends.
    for r in 0..4_u32 {
        let y = (r * 4 + 3) as f32 * row;
        timber(&mut s, &grain, Area(0., y + 1., FULL, row - 3.), 0x6e4e33, 12., true, 60 + r);
        for k in 0..4_u32 {
            let x = k as f32 * 128. + 40. + luck(r * 8 + k, 9) * 30.;
            timber(&mut s, &grain, Area(x, y - 2., row - 2., row + 2.), 0x8a6642, 24., false, 80 + r * 4 + k);
        }
    }
    s.grit(0.07, 0.8);
    s
}

/// Rough stones set in mortar, as in the walls that hold up hill roads.
fn rubble(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x8d857a, FITTING, 0., 0.95));
    let (cells, fine, rough, moss) = (stones(9, 11, 0.62, seed), clouds(100, 100, 3, seed + 3), clouds(24, 24, 4, seed + 5), clouds(4, 4, 4, seed + 8));
    s.each(|x, y, d| {
        let k = y * S + x;
        let c = cells[k];
        let face = step(0.02, 0.075, c.joint + rough[k] * 0.05);
        let v = 0.36 + luck(c.id, 1) * 0.3;
        let warm = luck(c.id, 2);
        let colour = mix([v * 0.98, v, v * 0.97], [v * 1.06, v * 0.95, v * 0.78], warm);
        // Each stone was split to a face of its own.
        let lean = (luck(c.id, 3) - 0.5) * (x as f32 % 40. - 20.) * 0.2;
        d.tone = mix(dim(tone(0x5e574c), 0.95 + fine[k] * 0.3), dim(colour, 1. + rough[k] * 0.4 + fine[k] * 0.34), face);
        d.tone = mix(d.tone, tone(0x4f5630), step(0.08, 0.46, moss[k] + fine[k] * 0.15) * 0.42);
        d.high = -14. + face * (15. + luck(c.id, 4) * 9. + lean + (c.joint * 34.).min(7.)) + rough[k] * 8. + fine[k] * 3.;
        d.rough = 0.93 - face * 0.06;
    });
    s.grit(0.07, 0.8);
    s
}

/// Concrete that shows the boards it was cast between.
fn concrete(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xbdb8ae, WALL, 0., 0.9));
    let (stain, fine, pores, runs) = (clouds(3, 3, 4, seed), clouds(60, 60, 3, seed + 20), clouds(128, 128, 1, seed + 40), clouds(40, 2, 3, seed + 60));
    s.each(|x, y, d| {
        let k = y * S + x;
        let board = y / 128;
        let line = (y % 128) as f32;
        let seam = 1. - step(0.5, 2.5, line.min(128. - line));
        d.tone = dim(d.tone, 1. + stain[k] * 0.2 + fine[k] * 0.12 + (luck(board as u32, 3) - 0.5) * 0.06);
        d.tone = mix(d.tone, tone(0x5a544a), step(0.05, 0.5, runs[k]) * 0.3 + seam * 0.3);
        let hole = step(0.43, 0.49, pores[k]);
        d.tone = dim(d.tone, 1. - hole * 0.2);
        d.high = fine[k] * 2. - hole * 4. + seam * 2.2 + (luck(board as u32, 5) - 0.5) * 2.;
        d.rough = 0.88 + fine[k] * 0.1;
    });
    s.grit(0.05, 0.5);
    s
}

/// The top of a flat roof: screed, dust in the corners and tide marks where puddles have dried.
fn roof(seed: u32) -> Sheet {
    let mut s = concrete(seed);
    let (pools, dust) = (clouds(3, 3, 4, seed + 90), clouds(6, 6, 4, seed + 95));
    s.each(|x, y, d| {
        let k = y * S + x;
        let edge = 1. - ((pools[k] - 0.12).abs() / 0.03).min(1.);
        d.tone = mix(d.tone, tone(0x4c443a), step(0.1, 0.3, pools[k]) * 0.3 + edge * 0.16);
        d.tone = mix(d.tone, tone(0xb3a184), step(0.1, 0.5, dust[k]) * 0.35);
        d.high -= step(0.05, 0.3, pools[k]) * 3.;
    });
    s
}

/// Corrugated sheets that lap over each other. The paint takes a colour, and the rust does not.
fn tin(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xe0e0de, WALL, 0., 0.42));
    let (rust, fine, runs) = (clouds(5, 5, 4, seed), clouds(70, 40, 3, seed + 20), clouds(52, 4, 2, seed + 30));
    s.each(|x, y, d| {
        let k = y * S + x;
        // Sheets are as wide as half a skin, and as long.
        let lap = (y % 256) as f32;
        let side = ((x + 9) % 256) as f32;
        d.high = wave(x, 26.) * 8.5 + step(0., 3., lap) * -1. * step(256., 200., lap) + if side < 2. { 1.5 } else { 0. };
        let fold = wave(x, 26.) * 0.5 + 0.5;
        let dirt = (1. - fold) * 0.1 + step(26., 0., lap) * 0.14 + step(0.1, 0.5, runs[k]) * 0.1;
        d.tone = dim(d.tone, 1. - dirt + fine[k] * 0.06);
        let near_lap = step(60., 0., lap.min(256. - lap)) * 0.16;
        let red = step(0.2, 0.34, rust[k] + fine[k] * 0.22 + near_lap * 0.6 + runs[k] * 0.12);
        d.tone = mix(d.tone, dim(tone(0x7d4a2b), 1. + fine[k] * 0.5), red);
        d.kind += (FITTING - d.kind) * red;
        d.rough += red * 0.45 + dirt * 0.6;
        // Screws with washers along every lap.
        let (u, v) = ((x as f32 / FULL * 13.).fract() * FULL / 13. - 19.7, lap - 14.);
        if u.hypot(v) < 2.6 {
            d.tone = grey(0.4);
            d.high += 3.;
        }
    });
    s
}

/// Slabs of slate, each thicker than its neighbour.
fn slate(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x24272b, FITTING, -20., 0.8));
    let (fine, rough, moss) = (clouds(90, 60, 3, seed), clouds(20, 20, 4, seed + 20), clouds(6, 6, 4, seed + 40));
    let rows = 12;
    let h = FULL / rows as f32;
    for r in (0..rows).rev() {
        let mut x = -s.between(0., 40.);
        let end = x + FULL;
        while x < end - 20. {
            let mut w = s.between(30., 62.);
            if x + w > end - 20. {
                w = end - x;
            }
            let (v, tint, over) = (s.between(0.27, 0.48), s.between(0., 1.), s.between(1., 9.));
            let (tilt, thick, cut) = (s.between(-3., 3.), s.between(8., 15.), s.between(0., 1.) < 0.3);
            let colour = mix([v * 0.94, v, v * 1.08], [v * 1.04, v * 0.99, v * 0.92], tint);
            let area = Area(x + 0.7, r as f32 * h, w - 1.4, h + over);
            let (x0, y0) = (area.0, area.1);
            s.within(area, |dx, dy, d| {
                let k = ((dy + y0) as i32).rem_euclid(S as i32) as usize * S + ((dx + x0) as i32).rem_euclid(S as i32) as usize;
                let side = dx.min(area.2 - dx) + rough[k] * 5.;
                let low = area.3 - dy + rough[k] * 9. - if cut { (dx / area.2 * 7.).min(6.) } else { 0. };
                if side < 0.4 || low < 0.6 {
                    return;
                }
                let lip = 1. - (low / 4.).min(1.);
                d.tone = dim(colour, 1. + rough[k] * 0.3 + fine[k] * 0.26 + lip * 0.15);
                d.tone = mix(d.tone, tone(0x767a45), step(0.16, 0.44, moss[k] + fine[k] * 0.2) * 0.5);
                d.tone = mix(d.tone, tone(0xa8a494), step(0.3, 0.4, -moss[k] + fine[k] * 0.3) * 0.4);
                // Every slab rises toward its lower edge, where it lies on the next.
                d.high = dy / h * thick + tilt * (dx / area.2 - 0.5) + rough[k] * 3. + fine[k] * 1.6 - lip * 2.;
                d.rough = 0.72 + fine[k] * 0.16;
            });
            x += w;
        }
    }
    s.grit(0.06, 0.4);
    s
}

/// Mud brick under many coats of whitewash, smoothed by hand.
fn mud(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xefe9dc, WALL, 0., 0.96));
    let (hands, stain, runs, fine) = (clouds(12, 9, 3, seed), clouds(3, 3, 4, seed + 20), clouds(36, 2, 3, seed + 40), clouds(110, 110, 2, seed + 60));
    s.each(|x, y, d| {
        let k = y * S + x;
        let clay = step(0.08, 0.46, stain[k]) * 0.3 + step(0.05, 0.42, runs[k]) * 0.34;
        d.tone = mix(dim(d.tone, 1. + hands[k] * 0.06 + fine[k] * 0.05), tone(0xa88a62), clay);
        d.high = hands[k] * 13. + fine[k] * 1.6;
    });
    // Bits of straw.
    for _ in 0..700 {
        let (x, y, l) = (s.between(0., FULL), s.between(0., FULL), s.between(3., 9.));
        let a = s.between(0., 3.);
        let (sn, cs) = a.sin_cos();
        for k in 0..l as i32 {
            let at = |v: f32| (v as i32).rem_euclid(S as i32) as usize;
            let d = &mut s.dots[at(y + sn * k as f32) * S + at(x + cs * k as f32)];
            d.tone = mix(d.tone, tone(0xc7ab74), 0.45);
            d.high += 0.7;
        }
    }
    cracks(&mut s, seed, 0.6);
    s.grit(0.04, 0.6);
    s
}

/// A pane with the edge of a curtain behind it.
fn pane(s: &mut Sheet, area: Area, high: f32) {
    let Area(_, _, w, h) = area;
    let curtain = [tone(0xa86f52), tone(0xb7ab88), tone(0x6e8791), tone(0x9c8a9f)][(s.random() * 4.) as usize % 4];
    let (share, side) = (if s.random() < 0.7 { s.between(0.16, 0.36) } else { 0. }, s.random() < 0.5);
    s.within(area, |x, y, d| {
        let t = (y / h * 0.75 + x / w * 0.25).clamp(0., 1.);
        let mut glass = mix(tone(0x4c5f6b), tone(0x141b20), step(0., 0.75, t));
        let from = if side { x / w } else { 1. - x / w };
        if from < share {
            let fold = 0.8 + (x * 0.9).sin() * 0.16;
            glass = mix(glass, dim(curtain, fold * 0.62), 0.7);
        }
        *d = Dot { tone: glass, kind: GLASS, high, rough: 0.08, shade: 0.9 };
    });
}

fn grille(s: &mut Sheet, Area(x, y, w, h): Area, bars: usize, hex: u32, high: f32) {
    let bar = stuff(hex, FITTING, high, 0.55);
    for f in [0.02, 0.34, 0.67, 0.98] {
        s.part(Area(x, y + h * f - 1.5, w, 3.), bar, 1.5, 0.05);
    }
    for i in 0..=bars {
        s.part(Area(x + (w - 3.) * i as f32 / bars as f32, y, 3., h), bar, 1.5, 0.05);
    }
}

fn window_modern(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let a = area_of(Skin::WINDOW_MODERN);
    let Area(x, y, w, h) = a;
    s.part(Area(x - 13., y - 13., w + 26., h + 26.), stuff(0xe6e2d9, WALL, 16., 0.85), 3., 0.03);
    s.put(a, stuff(0x9a958b, FITTING, -70., 0.8));
    s.part(Area(x + 3., y + 3., w - 6., h - 6.), stuff(0xb9bcbc, FITTING, -58., 0.45), 2., 0.03);
    for k in 0..2 {
        pane(&mut s, Area(x + 9. + k as f32 * w / 2., y + 9., w / 2. - 15., h - 18.), -76.);
    }
    grille(&mut s, a, 8, 0xe3e0d6, -20.);
    s.shade_under(Area(x, y, w, 46.), 0.5);
    s.part(Area(x - 22., y + h + 6., w + 44., 14.), stuff(0xd3cdc1, WALL, 48., 0.88), 3., 0.04);
    s.streaks(x - 20., x + w + 20., y + h + 20., 26, 130., 0.42);
    s
}

fn window_wood(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let grain = Grain::new(seed);
    let a = area_of(Skin::WINDOW_WOOD);
    let Area(x, y, w, h) = a;
    timber(&mut s, &grain, Area(x - 16., y - 16., w + 32., 16.), 0x6a462c, 22., true, 1);
    timber(&mut s, &grain, Area(x - 16., y, 16., h), 0x64412a, 20., false, 2);
    timber(&mut s, &grain, Area(x + w, y, 16., h), 0x6a462e, 20., false, 3);
    s.put(a, stuff(0x34231a, FITTING, -60., 0.8));
    for k in 0..2 {
        let x0 = x + k as f32 * w / 2. + 3.;
        let (wide, id) = (w / 2. - 6., 10 + k as u32 * 8);
        timber(&mut s, &grain, Area(x0, y + 2., wide, h - 4.), 0x83593a, -30., false, id);
        for r in 0..3 {
            pane(&mut s, Area(x0 + 9., y + 11. + r as f32 * (h - 12.) / 3., wide - 18., (h - 12.) / 3. - 9.), -52.);
        }
    }
    s.shade_under(Area(x, y, w, 40.), 0.5);
    timber(&mut s, &grain, Area(x - 26., y + h, w + 52., 14.), 0x76502f, 52., true, 30);
    s.streaks(x - 20., x + w + 20., y + h + 15., 18, 100., 0.34);
    s
}

fn window_spiti(seed: u32) -> Sheet {
    let mut s = mud(seed);
    let grain = Grain::new(seed);
    let a = area_of(Skin::WINDOW_SPITI);
    let Area(x, y, w, h) = a;
    let middle = x + w / 2.;
    // The black surround widens toward its foot.
    s.within(Area(middle - 124., y - 26., 248., h + 46.), |dx, dy, d| {
        let half = 98. + 24. * dy / (h + 46.);
        if (dx - 124.).abs() < half {
            let edge = step(0., 4., half - (dx - 124.).abs());
            *d = Dot { tone: dim(tone(0x1c1917), 0.9 + d.high * 0.02), kind: FITTING, high: 9. * edge + d.high * 0.6, rough: 0.9, shade: 1. };
        }
    });
    timber(&mut s, &grain, a, 0x7a2d22, -34., false, 3);
    for r in 0..3 {
        for k in 0..2 {
            pane(&mut s, Area(x + 9. + k as f32 * (w / 2. - 2.), y + 9. + r as f32 * (h - 6.) / 3., w / 2. - 16., (h - 6.) / 3. - 11.), -58.);
        }
    }
    s.shade_under(Area(x, y, w, 34.), 0.45);
    // Joists under a small roof of twigs.
    for i in 0..12 {
        timber(&mut s, &grain, Area(middle - 120. + i as f32 * 20., y - 44., 12., 18.), 0xa8542f, 52., true, 40 + i);
    }
    timber(&mut s, &grain, Area(middle - 128., y - 58., 256., 14.), 0x7a4a2c, 72., true, 60);
    s.part(Area(middle - 132., y - 72., 264., 14.), stuff(0xe4dac6, FITTING, 84., 0.95), 4., 0.1);
    s
}

/// A row of small openings with carved posts between them, along the whole upper floor.
fn window_kullu(seed: u32) -> Sheet {
    let mut s = planks(seed);
    let grain = Grain::new(seed + 1);
    s.put(Area(0., 118., FULL, 236.), stuff(0x23160d, FITTING, -70., 0.8));
    for k in 0..4_u32 {
        let x = k as f32 * 128.;
        if k % 2 == 0 {
            timber(&mut s, &grain, Area(x + 14., 132., 100., 208.), 0x6e4526, -34., false, k + 5);
            pane(&mut s, Area(x + 23., 142., 38., 186.), -60.);
            pane(&mut s, Area(x + 67., 142., 38., 186.), -60.);
        } else {
            // A lattice that lets air through.
            timber(&mut s, &grain, Area(x + 14., 132., 100., 208.), 0x7c5230, -30., false, k + 5);
            s.within(Area(x + 22., 141., 84., 190.), |dx, dy, d| {
                let cell = |v: f32| ((v / 14.).fract() - 0.5).abs();
                let hole = step(0.3, 0.2, cell(dx + dy).max(cell(dx - dy + 200.)));
                d.high -= hole * 34.;
                d.tone = mix(d.tone, tone(0x140c07), hole * 0.85);
            });
        }
        // Posts are turned in steps.
        for q in 0..6 {
            let wide = if q % 2 == 0 { 22. } else { 14. };
            timber(&mut s, &grain, Area(x - wide / 2., 118. + q as f32 * 39.4, wide, 39.4), 0x9c6838, if q % 2 == 0 { 26. } else { 14. }, false, 20 + k * 8 + q);
        }
    }
    s.shade_under(Area(0., 118., FULL, 60.), 0.5);
    for (y, id) in [(98., 70), (350., 71)] {
        timber(&mut s, &grain, Area(0., y, FULL, 22.), 0x9a6636, 30., true, id);
    }
    for i in 0..22 {
        timber(&mut s, &grain, Area(6. + i as f32 * 23.27, 372., 12., 16.), 0x5a3719, 44., true, 90 + i);
    }
    s
}

fn window_brick(seed: u32) -> Sheet {
    let mut s = brick(seed);
    let grain = Grain::new(seed);
    let a = area_of(Skin::WINDOW_BRICK);
    let Area(x, y, w, h) = a;
    s.part(Area(x - 16., y - 26., w + 32., 26.), stuff(0xb0a797, FITTING, 8., 0.9), 3., 0.08);
    s.put(a, stuff(0x2f3b34, FITTING, -64., 0.8));
    timber(&mut s, &grain, Area(x + 2., y + 2., w / 2. - 3., h - 4.), 0x4e7059, -24., false, 4);
    for r in 0..2 {
        s.part(Area(x + 12., y + 14. + r as f32 * h / 2., w / 2. - 24., h / 2. - 26.), stuff(0x44634e, FITTING, -31., 0.6), 4., 0.06);
    }
    pane(&mut s, Area(x + w / 2. + 5., y + 6., w / 2. - 12., h - 12.), -70.);
    grille(&mut s, Area(x + w / 2., y, w / 2., h), 5, 0x39463e, -34.);
    s.shade_under(Area(x, y, w, 40.), 0.5);
    s.part(Area(x - 12., y + h, w + 24., 12.), stuff(0xb0a797, FITTING, 30., 0.9), 3., 0.08);
    s
}

fn door(seed: u32, metal: bool) -> Sheet {
    let mut s = plaster(seed);
    let grain = Grain::new(seed);
    let a = area_of(if metal { Skin::DOOR_METAL } else { Skin::DOOR });
    let Area(x, y, w, h) = a;
    let (frame, leaf, panel) = if metal { (0x4a4f52, 0x5d7f8c, 0x55757f) } else { (0x5a3b26, 0x80502d, 0x6f4526) };
    if metal {
        s.part(Area(x - 13., y - 13., w + 26., h + 13.), stuff(frame, FITTING, 10., 0.5), 3., 0.04);
    } else {
        timber(&mut s, &grain, Area(x - 15., y - 15., w + 30., 15.), frame, 18., true, 1);
        timber(&mut s, &grain, Area(x - 15., y, 15., h), frame, 16., false, 2);
        timber(&mut s, &grain, Area(x + w, y, 15., h), frame, 16., false, 3);
    }
    s.put(a, stuff(0x1c1814, FITTING, -70., 0.9));
    for k in 0..2 {
        let (x0, wide) = (x + k as f32 * w / 2. + 1.5, w / 2. - 3.);
        if metal {
            s.part(Area(x0, y, wide, h), stuff(leaf, FITTING, -40., 0.45), 2., 0.04);
        } else {
            timber(&mut s, &grain, Area(x0, y, wide, h), leaf, -44., false, 6 + k as u32);
        }
        for r in 0..3 {
            let inner = Area(x0 + 11., y + 14. + r as f32 * h / 3., wide - 22., h / 3. - 26.);
            if metal {
                s.part(inner, stuff(panel, FITTING, -34., 0.5), 5., 0.04);
            } else {
                timber(&mut s, &grain, inner, panel, -55., false, 12 + r + k as u32 * 3);
            }
        }
    }
    s.part(Area(x + w / 2. - 13., y + h * 0.52, 8., 26.), stuff(0xc9a54a, FITTING, -28., 0.35), 3., 0.02);
    s.shade_under(Area(x, y, w, 60.), 0.5);
    s
}

/// The slats of a rolling shutter, which take the colour of the shop.
fn slat(d: &mut Dot, y: f32, pitch: f32, fine: f32) {
    let t = (y / pitch).fract();
    let bulge = (t * std::f32::consts::PI).sin();
    let gap = step(0.1, 0., t.min(1. - t));
    d.tone = dim(tone(0xdcdcd8), 0.86 + bulge * 0.14 - gap * 0.4 + fine * 0.07);
    d.high = bulge * 9. - gap * 5.;
    (d.kind, d.rough) = (WALL, 0.45 + gap * 0.3);
}

fn slats(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xdcdcd8, WALL, 0., 0.45));
    let (fine, runs) = (clouds(60, 20, 3, seed), clouds(50, 3, 3, seed + 9));
    s.each(|x, y, d| {
        let k = y * S + x;
        slat(d, y as f32, FULL / 40., fine[k]);
        let rust = step(0.24, 0.42, runs[k] + fine[k] * 0.3);
        d.tone = mix(d.tone, tone(0x7a5236), rust * 0.6);
        d.rough += rust * 0.3;
    });
    s
}

fn shutter(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let a = area_of(Skin::SHUTTER);
    let Area(x, y, w, h) = a;
    let fine = clouds(60, 20, 3, seed);
    s.within(a, |dx, dy, d| {
        let k = (dy + y) as usize % S * S + (dx + x) as usize % S;
        slat(d, dy, h / 31., fine[k]);
        d.high -= 90.;
    });
    s.part(Area(x + w / 2. - 34., y + h - 34., 68., 10.), stuff(0x3b3f42, FITTING, -74., 0.4), 3., 0.02);
    s.part(Area(x, y + h - 14., w, 14.), stuff(0x82878a, FITTING, -78., 0.5), 3., 0.04);
    s.streaks(x, x + w, y, 30, 260., 0.28);
    s.shade_under(Area(x, y, w, 70.), 0.62);
    s.part(Area(x - 8., y - 24., w + 16., 24.), stuff(0x83888b, FITTING, 24., 0.5), 4., 0.04);
    s
}

const GOODS: [u32; 12] = [0xc9452f, 0xe0b13c, 0x3f7f5a, 0x3a66a8, 0xd9d2c2, 0xb8622e, 0x8a3f6a, 0x6fa2b8, 0xe8e4da, 0x2f2f38, 0xd98a9a, 0x7da04c];

/// Boxes, bottles, tins and bags on a shelf whose board starts at `floor`.
fn stock(s: &mut Sheet, x0: f32, x1: f32, floor: f32, most: f32) {
    let mut x = x0;
    while x < x1 - 12. {
        let kind = s.random();
        let hex = GOODS[(s.random() * 12.) as usize % 12];
        let (w, h) = (s.between(11., 28.), most * s.between(0.55, 0.96));
        // The same thing stands there several times.
        let times = 1 + (s.random() * 3.6) as usize;
        for _ in 0..times {
            if x + w > x1 {
                break;
            }
            let area = Area(x, floor - h, w, h);
            let (top, label) = (tone(hex), if kind < 0.5 { grey(0.92) } else { dim(tone(hex), 0.6) });
            s.within(area, |dx, dy, d| {
                let across = (dx / w * 2. - 1.).abs();
                // Bottles and tins are round, and bottles have necks.
                let round = kind < 0.45;
                if kind < 0.25 && dy < h * 0.3 && across > 0.42 {
                    return;
                }
                let t = dy / h;
                let colour = if t > 0.45 && t < 0.78 && across < 0.8 { label } else { top };
                let light = if round { 1.06 - across.powi(2) * 0.5 } else { 1. - step(0.86, 1., across) * 0.3 };
                *d = Dot { tone: dim(colour, light), kind: FITTING, high: d.high.max(-60.) + if round { (1. - across * across).sqrt() * 14. } else { 12. }, rough: 0.45, shade: d.shade };
            });
            x += w + 0.8;
        }
        x += s.between(0.5, 5.);
    }
}

/// Shelves full of goods, for the back and the sides of a shop.
fn goods(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x4a3a2b, FITTING, -90., 0.8));
    for r in 0..6 {
        let floor = (r + 1) as f32 * FULL / 6. - 6.;
        s.shade_under(Area(0., floor - 79., FULL, 60.), 0.55);
        stock(&mut s, 2., FULL - 2., floor, 70.);
        s.part(Area(0., floor, FULL, 6.), stuff(0x9b7a55, FITTING, 0., 0.7), 2., 0.08);
    }
    for k in 0..4 {
        s.part(Area(k as f32 * FULL / 4. - 3., 0., 6., FULL), stuff(0x8c6c4a, FITTING, 0., 0.7), 2., 0.08);
    }
    s
}

fn shop(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let a = area_of(Skin::SHOP);
    let Area(x, y, w, h) = a;
    // The dark behind the goods counts as glass, so that it is lit after dark.
    s.put(a, Stuff { tone: tone(0x2c2219), kind: GLASS, high: -140., rough: 0.6 });
    for r in 0..4 {
        let floor = y + 74. + r as f32 * 62.;
        stock(&mut s, x + 12., x + w - 12., floor, 46.);
        s.part(Area(x + 8., floor, w - 16., 6.), stuff(0x7b5d3d, FITTING, -70., 0.7), 2., 0.06);
    }
    // Packets hang in strips from the lintel.
    for k in 0..9 {
        let at = x + 16. + k as f32 * 50. + luck(k, 4) * 16.;
        let hex = GOODS[(luck(k, 6) * 12.) as usize % 12];
        for q in 0..5 {
            s.part(Area(at, y + 4. + q as f32 * 15., 12., 13.), stuff(hex, FITTING, -20., 0.3), 3., 0.1);
        }
    }
    let grain = Grain::new(seed);
    timber(&mut s, &grain, Area(x + 18., y + h - 104., w - 150., 104.), 0x8f633b, -10., false, 3);
    timber(&mut s, &grain, Area(x + 12., y + h - 114., w - 138., 14.), 0xbb9160, 10., true, 4);
    s.shade_under(Area(x, y, w, 150.), 0.6);
    s.part(Area(x - 8., y - 22., w + 16., 22.), stuff(0x787e81, FITTING, 20., 0.5), 4., 0.04);
    s
}

/// One flat of a tower: a balcony in front of a window and a door.
fn flat(seed: u32) -> Sheet {
    let mut s = plaster(seed);
    let a = area_of(Skin::FLAT);
    s.put(a, stuff(0xb9b2a6, WALL, -300., 0.9));
    s.shade_under(Area(a.0, a.1, a.2, 170.), 0.62);
    s.part(Area(92., 118., 150., 252.), stuff(0x958d80, FITTING, -290., 0.6), 3., 0.03);
    pane(&mut s, Area(100., 126., 134., 240.), -310.);
    s.part(Area(282., 138., 130., 154.), stuff(0x958d80, FITTING, -290., 0.6), 3., 0.03);
    pane(&mut s, Area(290., 146., 114., 138.), -310.);
    for (x, hex) in [(110., 0xb5483a), (150., 0xd8cfb8), (196., 0x3f6f9a), (330., 0xc9a13f)] {
        s.part(Area(x, 322., 34., 40.), stuff(hex, FITTING, -120., 0.9), 3., 0.1);
    }
    s.part(Area(48., 352., 416., 104.), stuff(0xf0ece2, WALL, 60., 0.88), 5., 0.03);
    s.part(Area(44., 344., 424., 14.), stuff(0xc5beb1, FITTING, 78., 0.85), 4., 0.04);
    s.streaks(48., 464., 456., 24, 56., 0.4);
    s
}

/// A railing of iron bars. Its fourth channel is where there is iron.
fn rail_iron(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x67727b, 0., 0., 0.5));
    let mut bar = |Area(x, y, w, h): Area, flat: bool, high: f32| {
        s.within(Area(x, y, w, h), |dx, dy, d| {
            let t = if flat { dy / h } else { dx / w } * 2. - 1.;
            *d = Dot { tone: tone(0x76818a), kind: 1., high: high + (1. - t * t).sqrt() * w.min(h) * 2.5, rough: 0.5, shade: 1. };
        });
    };
    for i in 0..16 {
        bar(Area(i as f32 * 32. + 10., 0., 11., FULL), false, 0.);
    }
    bar(Area(0., FULL * 0.3, FULL, 12.), true, 4.);
    bar(Area(0., FULL - 30., FULL, 20.), true, 4.);
    bar(Area(0., 4., FULL, 28.), true, 10.);
    s
}

/// Carved boards with openings between them.
fn rail_wood(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x8a5a32, 1., 0., 0.75));
    let grain = Grain::new(seed);
    for i in 0..8 {
        let x = i as f32 * 64.;
        timber(&mut s, &grain, Area(x + 14., 0., 50., FULL), 0x96643a, 0., false, i);
        timber(&mut s, &grain, Area(x, 0., 14., FULL), 0x7b5029, 24., false, i + 20);
        for (a, b, w, h) in [(23., 96., 10., 300.), (45., 96., 10., 300.), (28., 196., 22., 60.), (32., 110., 14., 24.), (32., 350., 14., 24.)] {
            s.within(Area(x + a, b, w, h), |_, _, d| d.kind = 0.);
        }
    }
    for (y, h, id) in [(0., 44., 50), (416., 40., 51), (478., 34., 52)] {
        timber(&mut s, &grain, Area(0., y, FULL, h), 0xa8743f, 30., true, id);
    }
    s.each(|_, y, d| {
        if !(96..=396).contains(&y) || d.kind > 0.01 {
            d.kind = 1.;
        }
    });
    s
}

/// Firewood and brush stacked around the edge of a roof in Spiti.
fn brush(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x3a2b1e, 0., -40., 0.95));
    s.within(Area(0., 196., FULL, FULL - 196.), |_, _, d| d.kind = 1.);
    for n in 0..1300 {
        let t = n as f32 / 1300.;
        let (x, y) = (s.between(0., FULL), 96. + (1. - s.random() * (0.35 + 0.65 * t)) * (FULL - 96.));
        let (l, w) = (s.between(30., 100.), s.between(4., 9.));
        let v = s.between(0.22, 0.52);
        let grey_ = s.random();
        let a = s.between(-0.4, 0.4) + if s.random() < 0.14 { 1.4 } else { 0. };
        let (sn, cs) = a.sin_cos();
        let colour = mix([v, v * 0.74, v * 0.5], [v, v * 0.95, v * 0.86], grey_ * 0.6);
        let steps = (l * 1.6) as i32;
        for k in 0..steps {
            let along = k as f32 / steps as f32 * l;
            for q in 0..=(w * 1.6) as i32 {
                let across = q as f32 / 1.6 - w / 2.;
                let (px, py) = (x + cs * along - sn * across, y + sn * along + cs * across);
                if py < 2. || py >= FULL {
                    continue;
                }
                let d = &mut s.dots[py as usize * S + (px as i32).rem_euclid(S as i32) as usize];
                let t = across / w * 2.;
                *d = Dot { tone: dim(colour, 1.05 - t * t * 0.45), kind: 1., high: t.mul_add(-t, 1.).max(0.).sqrt() * w * 2.4 + n as f32 * 0.02, rough: 0.9, shade: 1. };
            }
        }
    }
    s
}

/// Bands of paint that warn of the drop beside a hill road. The light ones take a colour.
fn bands(seed: u32) -> Sheet {
    let mut s = concrete(seed);
    let (chip, fine, stain) = (clouds(16, 12, 4, seed + 70), clouds(70, 70, 3, seed + 75), clouds(4, 4, 4, seed + 78));
    s.each(|x, y, d| {
        let k = y * S + x;
        // Six bands to a repeat, three of them black.
        let t = (x as f32 / FULL * 6. + chip[k] * 0.02).rem_euclid(6.);
        let dark = (t as u32) % 2 == 0;
        let gone = step(0.24, 0.3, chip[k] + fine[k] * 0.2 + step(50., 0., y as f32) * 0.16);
        let coat = if dark { tone(0x2a2823) } else { tone(0xefece4) };
        let coat = mix(dim(coat, 1. + fine[k] * 0.12), tone(0x8a7b63), step(0.05, 0.5, stain[k]) * 0.42);
        d.tone = mix(coat, dim(d.tone, 0.86), gone);
        d.kind = if dark { FITTING } else { WALL + (FITTING - WALL) * gone };
        d.high += (1. - gone) * 1.2;
        d.rough = 0.62 + gone * 0.3;
    });
    s.streaks(0., FULL, 0., 26, 420., 0.3);
    s
}

/// Sheet metal with a few scratches and dents.
fn metal(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xe2e2e0, WALL, 0., 0.5));
    let (dents, fine, rust, brushed) = (clouds(4, 4, 2, seed), clouds(120, 120, 2, seed + 10), clouds(7, 7, 4, seed + 20), clouds(6, 160, 2, seed + 30));
    s.each(|x, y, d| {
        let k = y * S + x;
        let red = step(0.34, 0.44, rust[k] + fine[k] * 0.12);
        d.tone = mix(dim(d.tone, 1. + brushed[k] * 0.05 + fine[k] * 0.03), tone(0x84543a), red * 0.7);
        d.high = dents[k] * 3. + fine[k] * 0.1;
        d.rough = 0.48 + brushed[k] * 0.12 + red * 0.4;
    });
    s
}

fn cloth(seed: u32, stripes: bool) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xe9e6de, WALL, 0., 0.96));
    let (folds, stain) = (clouds(5, 4, 3, seed), clouds(4, 4, 4, seed + 20));
    s.each(|x, y, d| {
        let k = y * S + x;
        let weave = ((x % 4 < 2) ^ (y % 4 < 2)) as u32 as f32 - 0.5;
        if stripes && (x / 32) % 2 == 0 {
            (d.tone, d.kind) = (tone(0xe8e3d6), FITTING);
        }
        d.tone = dim(d.tone, 1. + weave * 0.05 + folds[k] * 0.1);
        d.tone = mix(d.tone, tone(0x8a7c66), step(0.1, 0.5, stain[k]) * 0.3);
        d.high = weave * 0.7 + folds[k] * 12.;
    });
    s
}

/// Panels of carved cedar: a flower in a ring, between bands of leaves.
fn carved(seed: u32) -> Sheet {
    let mut s = planks(seed);
    let grain = Grain::new(seed);
    let fine = clouds(120, 120, 2, seed + 5);
    // The boards behind are gone under the carving.
    let cell = FULL / 6.;
    s.each(|x, y, d| {
        let k = y * S + x;
        let (u, v) = ((x as f32 % cell) - cell / 2., (y as f32 % cell) - cell / 2.);
        let (r, a) = (u.hypot(v), v.atan2(u));
        let petals = 24. + 7. * (a * 8.).cos();
        let square = u.abs().max(v.abs());
        let mut high = 0.;
        if square > cell / 2. - 5. {
            high = 9.;
        } else if r < 7. {
            high = 8. - r * 0.4;
        } else if r < petals {
            high = 6. * (1. - ((r - 7.) / (petals - 7.) * 2. - 1.).powi(2)) + 1.;
        } else if r > 32. && r < 36.5 {
            high = 7.;
        } else if square > 30. && (u.abs() - v.abs()).abs() < 7. {
            high = 5.;
        }
        let g = grain.at(x, y, true, (y as f32 / cell) as u32);
        let deep = 1. - high / 9.;
        d.tone = dim(tone(0xb9a48c), 1. + g * 0.14 - deep * 0.32 + fine[k] * 0.1);
        (d.kind, d.rough) = (WALL, 0.72);
        d.high = high * 1.7 + g * 0.5;
    });
    s
}

fn glass(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x1b242a, GLASS, 0., 0.05));
    let (dust, bend) = (clouds(8, 8, 4, seed), clouds(5, 5, 2, seed + 9));
    s.each(|x, y, d| {
        let k = y * S + x;
        let film = step(0.05, 0.5, dust[k]);
        d.tone = mix(d.tone, tone(0x6d6a60), film * 0.12);
        d.rough = 0.05 + film * 0.16;
        // Old panes are not quite flat.
        d.high = bend[k] * 1.4;
    });
    s
}

/// The ends of split logs, stacked for the winter.
fn logs(seed: u32) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0x1f1812, FITTING, -60., 0.95));
    let (cells, fine) = (stones(16, 18, 0.5, seed), clouds(120, 120, 2, seed + 4));
    s.each(|x, y, d| {
        let k = y * S + x;
        let c = cells[k];
        let face = step(0.045, 0.1, c.joint);
        let ring = (c.middle * 70. + luck(c.id, 1) * 9.).sin();
        let bark = step(0.16, 0.08, c.joint);
        let v = 0.5 + luck(c.id, 2) * 0.24;
        let wood = dim([v * 1.12, v * 0.88, v * 0.62], 1. + ring * 0.1 + fine[k] * 0.3);
        d.tone = mix(d.tone, mix(wood, tone(0x4a3727), bark), face);
        d.high = -60. + face * (60. + (luck(c.id, 3) - 0.5) * 40.) + fine[k] * 3.;
    });
    s
}

/// Prayer flags: sky, air, fire, water and earth, with rows of small print. A flag is a tenth of the sheet wide.
fn flags(seed: u32) -> Sheet {
    let mut s = cloth(seed, false);
    let fine = clouds(100, 100, 2, seed + 8);
    s.each(|x, y, d| {
        let k = y * S + x;
        let t = x as f32 / FULL * 10.;
        let base = tone([0x2f6aa8, 0xe9e4d6, 0xb8322a, 0x3f8550, 0xdba92f][t as usize % 5]);
        let (u, v) = (t.fract(), y as f32 / FULL);
        let line = (v * 26.).fract();
        let words = luck((u * 34.) as u32 + (v * 26.) as u32 * 64 + t as u32 * 9000, 3) > 0.35;
        let inside = u > 0.12 && u < 0.88 && v > 0.1 && v < 0.92;
        // A horse in the middle carries the wishes away.
        let picture = (u - 0.5).abs() < 0.2 && (v - 0.5).abs() < 0.14;
        let ink = inside && ((!picture && line < 0.55 && words) || (picture && luck((u * 26.) as u32 * 7 + (v * 30.) as u32 + t as u32, 5) > 0.42));
        d.tone = dim(base, 1. + d.high * 0.012 + fine[k] * 0.08);
        if ink {
            d.tone = mix(d.tone, tone(0x1c1a22), 0.62);
        }
        d.kind = FITTING;
    });
    s
}

/// What the boards over the shops say in Hindi and English, and their colours: ground, words and lines. The names are made up.
pub const BOARDS: [(&str, &str, u32, u32, u32); 28] = [
    ("किराना स्टोर", "GENERAL STORE", 0xb3241c, 0xfff3c4, 0xffd23c), ("चाय • समोसा", "TEA & SNACKS", 0x1d6b3a, 0xffffff, 0xffe14a),
    ("दवाई की दुकान", "MEDICAL STORE", 0xffffff, 0x1a7f3c, 0xc3271d), ("शुद्ध शाकाहारी", "PURE VEG FOOD", 0xf0a51c, 0x7d1410, 0xffffff),
    ("मोबाइल रिपेयर", "MOBILE REPAIR", 0x153f8f, 0xffffff, 0xffd23c), ("फल एवं सब्ज़ी", "FRUIT & VEG", 0xe8e2cf, 0x1d6b3a, 0xb3241c),
    ("टायर पंचर", "TYRE PUNCTURE", 0x17181a, 0xffd23c, 0xffffff), ("कपड़े वाला", "CLOTH HOUSE", 0x7b1f55, 0xffe9b0, 0xffffff),
    ("होटल देवदार", "HOTEL DEODAR", 0x0f4f5c, 0xffffff, 0xffd58a), ("ऊनी शॉल", "WOOLLEN SHAWLS", 0x8c2130, 0xffe9b0, 0xffffff),
    ("सेब मंडी", "APPLE TRADERS", 0xc3271d, 0xffffff, 0xd8f0a0), ("गेस्ट हाउस", "GUEST HOUSE", 0x24477f, 0xffffff, 0xffd23c),
    ("हार्डवेयर", "HARDWARE & PAINT", 0xd9d2c2, 0x17346b, 0xc3271d), ("मिठाई भंडार", "SWEET HOUSE", 0xe25a86, 0xffffff, 0xfff1a0),
    ("ऑटो पार्ट्स", "AUTO SPARES", 0x274a2f, 0xffe14a, 0xffffff), ("पुस्तक भंडार", "BOOK DEPOT", 0xf3e9c8, 0x7d1410, 0x153f8f),
    ("दूध डेयरी", "DAIRY & CURD", 0x2c7fb8, 0xffffff, 0xfff3c4), ("साइकिल रिपेयर", "CYCLE WORKS", 0xe9e4d2, 0x9c2a1d, 0x24477f),
    ("नाई की दुकान", "HAIR SALOON", 0x3a3f8a, 0xffffff, 0xff9a8a), ("दर्ज़ी मास्टर", "TAILORS & DRAPERS", 0x5b3a21, 0xffe2a8, 0xffffff),
    ("सूखे मेवे", "DRY FRUITS", 0x7a4a12, 0xfff0c8, 0xffcf4a), ("पहाड़ी ढाबा", "PAHARI DHABA", 0xffcf2e, 0xa81d16, 0x1d6b3a),
    ("ट्रेकिंग का सामान", "TREK & CAMP GEAR", 0x18453b, 0xffffff, 0xff9a3c), ("ब्यास कैफ़े", "BEAS CAFE", 0x2a211c, 0xf4e6cf, 0xe0813a),
    ("नेगी टी स्टॉल", "NEGI TEA STALL", 0x9fc9d6, 0x8c1f1a, 0x17346b), ("हिमालयन भोजनालय", "HIMALAYAN HIGHWAY RESTAURANT", 0xb3241c, 0xffe14a, 0xffffff),
    ("राजमा चावल • सिड्डू", "RAJMA RICE • SIDDU • THALI", 0xf3e9c8, 0x8c1f1a, 0x1d6b3a), ("चाय • मैगी • परांठा", "CHAI • MAGGI • PARATHA", 0xffcf2e, 0x17346b, 0xa81d16),
];

/// Four boards, each as wide as the sheet.
fn signs(seed: u32, from: usize) -> Sheet {
    let mut s = Sheet::new(seed, stuff(0xffffff, FITTING, 0., 0.42));
    let mut c = Canvas::new(S, S);
    let rgb = |hex: u32| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
    let (wide, tall) = (S as f64, S as f64 / 4.);
    for k in 0..4 {
        let (hindi, english, ground, words, line) = BOARDS[from + k];
        let y = k as f64 * tall;
        c.ink(rgb(ground));
        c.fill_rect(0., y, wide, tall);
        c.ink(rgb(line));
        c.line_width(3.);
        c.round_rect(7., y + 7., wide - 14., tall - 14., 8.);
        c.stroke();
        c.ink(rgb(words));
        c.text(hindi, [wide / 2., y + 65.], 56., wide - 60., Align::Centre, Weight::Heavy);
        c.ink(rgb(line));
        c.text(english, [wide / 2., y + 104.], 31., wide - 70., Align::Centre, Weight::Heavy);
    }
    let texels = c.texels();
    let (dust, fine) = (clouds(5, 12, 4, seed), clouds(90, 90, 2, seed + 4));
    s.each(|x, y, d| {
        let k = y * S + x;
        let t = &texels[k * 4..k * 4 + 3];
        let row = (y % 128) as f32;
        d.tone = mix([t[0], t[1], t[2]].map(|v| v as f32 / 255.), tone(0x9a8c74), step(0.08, 0.5, dust[k]) * 0.26 + step(96., 128., row) * 0.12);
        d.tone = dim(d.tone, 1. + fine[k] * 0.05);
        // The board is held by a frame.
        let edge = row.min(127. - row).min(x as f32).min(FULL - 1. - x as f32);
        if edge < 3. {
            (d.tone, d.high, d.rough) = (dim(tone(0x9a9da0), 0.8 + edge * 0.1), 12., 0.4);
        }
    });
    s
}

fn paint_one(skin: u32) -> Sheet {
    let seed = 101 + skin * 977;
    match skin {
        Skin::PLASTER => plaster(seed),
        Skin::BRICK => brick(seed),
        Skin::STONE => stone(seed),
        Skin::CONCRETE => concrete(seed),
        Skin::TIN => tin(seed),
        Skin::SLATE => slate(seed),
        Skin::PLANKS => planks(seed),
        Skin::MUD => mud(seed),
        Skin::WINDOW_MODERN => window_modern(seed),
        Skin::WINDOW_WOOD => window_wood(seed),
        Skin::WINDOW_SPITI => window_spiti(seed),
        Skin::WINDOW_KULLU => window_kullu(seed),
        Skin::DOOR => door(seed, false),
        Skin::DOOR_METAL => door(seed, true),
        Skin::SHUTTER => shutter(seed),
        Skin::SHOP => shop(seed),
        Skin::FLAT => flat(seed),
        Skin::WINDOW_BRICK => window_brick(seed),
        Skin::RAIL_IRON => rail_iron(seed),
        Skin::RAIL_WOOD => rail_wood(seed),
        Skin::BRUSH => brush(seed),
        Skin::ROOF => roof(seed),
        Skin::BANDS => bands(seed),
        Skin::RUBBLE => rubble(seed),
        Skin::WORN => worn(seed),
        Skin::METAL => metal(seed),
        Skin::CLOTH => cloth(seed, false),
        Skin::AWNING => cloth(seed, true),
        Skin::GOODS => goods(seed),
        Skin::CARVED => carved(seed),
        Skin::GLASS => glass(seed),
        Skin::SLATS => slats(seed),
        Skin::LOGS => logs(seed),
        Skin::FLAGS => flags(seed),
        Skin::SIGNS => signs(seed, 0),
        Skin::SIGNS_TWO => signs(seed, 4),
        Skin::SIGNS_THREE => signs(seed, 8),
        Skin::SIGNS_FOUR => signs(seed, 12),
        Skin::SIGNS_FIVE => signs(seed, 16),
        Skin::SIGNS_SEVEN => signs(seed, 24),
        _ => signs(seed, 20),
    }
}

/// Every skin, one layer after another.
pub struct Skins {
    /// Red, green and blue in sRGB, and what the place is made of. Alpha is not sRGB.
    pub colour: Picture,
    /// How far the surface leans toward growing u and toward growing v (128 is not at all), its roughness, and how much
    /// light reaches it.
    pub surface: Picture,
}

/// Paints all skins, on all threads.
pub fn paint_skins() -> Skins {
    let layers: Vec<(Vec<u8>, Vec<u8>)> = (0..SKINS as u32).into_par_iter().map(|k| paint_one(k).done()).collect();
    let mut colour = Vec::with_capacity(SKINS * S * S * 4);
    let mut surface = Vec::with_capacity(SKINS * S * S * 4);
    for (c, m) in layers {
        colour.extend_from_slice(&c);
        surface.extend_from_slice(&m);
    }
    let of = |texels, srgb| Picture { width: S as u32, height: S as u32, layers: SKINS as u32, srgb, texels };
    Skins { colour: of(colour, true), surface: of(surface, false) }
}
