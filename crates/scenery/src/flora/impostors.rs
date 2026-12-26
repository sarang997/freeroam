//! Pictures of every plant for the distance, from eight sides and from three heights.
//!
//! One page of `PAGE` texels holds three rows of cells, one for each of `RISES`, the lowest first. Slender plants have eight
//! cells in a row, one for each eighth of a turn. Wide ones have four that are twice as wide, and go on with the last
//! four on the page after. See [`Far`] for where to look, and how large the card is.
use super::paint::{to_linear, Painted};
use super::shapes::{form_of, Model, Plant, SHAPES};
use super::raster::{tangents, Film, Seen, View};
use super::sheet::{copies, gather, Layer, Sheets};
use super::space::{add, cross, dot, sub, unit, V3};
use crate::Mesh;
use rayon::prelude::*;
use std::sync::LazyLock;

/// Heights above level from which plants are drawn, in radians.
pub const RISES: [f32; 3] = [0., 0.5, 1.05];
/// Sides from which they are drawn.
pub const SIDES: usize = 8;
/// Texels of a page, across and down.
pub const PAGE: [usize; 2] = [512, 384];
const CELL: usize = PAGE[1] / RISES.len();
/// Sizes of a page. In the smallest a cell is still a whole block.
const SIZES: usize = 5;
/// Spots drawn for each texel, in both directions.
const FINE: usize = 2;

/// Where the pictures of one shape are, and how large its cards are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Far {
    /// First page.
    pub page: u32,
    /// Sides on one page: 8, or 4 for wide plants.
    pub across: u32,
    /// Farthest reach from the trunk, and the lowest and highest point, for a plant one unit high. A card seen from the
    /// height `r` is `2 * radius` wide and `(high - low) * cos(r) + 2 * radius * sin(r)` high, and has its middle over the
    /// foot at `(low + high) / 2`.
    pub radius: f32,
    pub low: f32,
    pub high: f32,
}

impl Far {
    /// Half the height of the card.
    pub fn half(&self, rise: f32) -> f32 {
        (self.high - self.low) / 2. * rise.cos() + self.radius * rise.sin()
    }
}

/// Where everything will be, before anything is drawn.
pub fn plan_far(plants: &[Plant]) -> (Vec<Far>, u32) {
    let mut page = 0;
    let far = plants
        .iter()
        .enumerate()
        .map(|(shape, plant)| {
            let model = form_of(shape).0;
            let aspect = model.aspect();
            let (mut radius, mut low, mut high) = (0f32, 0f32, 0f32);
            for v in &plant.near.vertices {
                let p = v.position;
                (radius, low, high) = (radius.max(p[0].hypot(p[2]) * aspect), low.min(p[1]), high.max(p[1]));
            }
            // Shrubs are wide too, but too small to need it.
            let wide = aspect > 0.3 && model != Model::Shrub;
            let far = Far { page, across: if wide { 4 } else { 8 }, radius: radius * 1.03, low, high: high * 1.02 };
            page += if wide { 2 } else { 1 };
            far
        })
        .collect();
    (far, page)
}

/// Draws all pages. Colours and cover are as on the leaves' own sheet. The shape holds the normal toward the right and
/// toward the lower edge of the picture, how much light comes through, and how open a place is.
pub fn draw_far(plants: &[Plant], sheets: &Sheets) -> (Vec<Far>, Sheets) {
    assert_eq!(plants.len(), SHAPES);
    let (far, pages) = plan_far(plants);
    let owner = |page: u32| far.iter().rposition(|f| f.page <= page).unwrap_or(0);
    let made: Vec<_> = (0..pages)
        .into_par_iter()
        .map(|page| {
            let shape = owner(page);
            copies(draw_page(&plants[shape].near, form_of(shape).0.aspect(), &far[shape], page - far[shape].page, sheets), PAGE[0], SIZES, true)
        })
        .collect();
    (far, gather(&made, PAGE[0] as u32, PAGE[1] as u32))
}

fn draw_page(mesh: &Mesh, aspect: f32, far: &Far, part: u32, sheets: &Sheets) -> Painted {
    let [width, height] = PAGE;
    let across = far.across as usize;
    let wide = width / across;
    let mut page = Painted { colour: vec![[0.; 4]; width * height], shape: vec![[0., 0., 0.5, 0.7]; width * height] };
    let cells: Vec<(usize, usize)> = (0..RISES.len()).flat_map(|row| (0..across).map(move |c| (row, c))).collect();
    let drawn: Vec<Vec<[[f32; 4]; 2]>> = cells
        .par_iter()
        .map(|&(row, column)| {
            let turn = (part as usize * across + column) as f32 / SIDES as f32 * std::f32::consts::TAU;
            let (w, h) = (wide * FINE, CELL * FINE);
            let view = View::from(turn, RISES[row], [0., (far.low + far.high) / 2., 0.], [w as f32 / (2. * far.radius), h as f32 / (2. * far.half(RISES[row]))]);
            let mut film = Film::new(w, h);
            draw_plant(&mut film, &view, mesh, aspect, sheets);
            (0..wide * CELL)
                .map(|i| {
                    let (x, y) = (i % wide, i / wide);
                    let (mut colour, mut shape, mut n) = ([0f32; 4], [0f32; 4], 0f32);
                    for k in 0..FINE * FINE {
                        let o = (y * FINE + k / FINE) * w + x * FINE + k % FINE;
                        if film.depth[o] > f32::NEG_INFINITY {
                            let s = &film.seen[o];
                            for c in 0..3 {
                                colour[c] += s.colour[c];
                            }
                            let lean = [dot(s.normal, view.right), -dot(s.normal, view.up), s.through, s.open];
                            for c in 0..4 {
                                shape[c] += lean[c];
                            }
                            n += 1.;
                        }
                    }
                    let share = 1. / n.max(1.);
                    let colour = colour.map(|v| v * share);
                    [[colour[0], colour[1], colour[2], n / (FINE * FINE) as f32], shape.map(|v| v * share)]
                })
                .collect()
        })
        .collect();
    for ((row, column), cell) in cells.into_iter().zip(drawn) {
        for (i, [colour, shape]) in cell.into_iter().enumerate() {
            let o = (row * CELL + i / wide) * width + column * wide + i % wide;
            page.colour[o] = colour;
            page.shape[o] = shape;
        }
    }
    page
}

/// Bytes in sRGB as linear light.
pub static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|i| to_linear(i as f32 / 255.)));

/// Draws a plant one unit high, with the leaves of the sheets on it.
pub fn draw_plant(film: &mut Film, view: &View, mesh: &Mesh, aspect: f32, sheets: &Sheets) {
    let place = |i: usize| -> V3 {
        let p = mesh.vertices[i].position;
        [p[0] * aspect, p[1], p[2] * aspect]
    };
    let linear = &*LINEAR;
    let side = sheets.colour.width as f32;
    let begin = |c: [usize; 3], area: f32| {
        let uv = c.map(|i| mesh.vertices[i].uv);
        let texels = ((uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[1][1] - uv[0][1]) * (uv[2][0] - uv[0][0])).abs() * side * side;
        let level = (0.5 * (texels / area.abs()).log2()).round().clamp(0., 6.) as usize;
        let layer = (mesh.vertices[c[0]].material & 255) as usize;
        let at = c.map(place);
        let flat = unit(cross(sub(at[1], at[0]), sub(at[2], at[0])));
        // A card seen from its edge shows nothing but streaks, so it fades out, as in the shader.
        let facing = dot(flat, view.back).abs();
        let least = if Layer::ALL[layer].is_bark() { 0. } else { 128. + 127. * (1. - ((facing - 0.08) / 0.22).clamp(0., 1.)) };
        (level, layer, least, tangents(at, uv))
    };
    film.draw(view, mesh, place, begin, |(level, layer, least, [t, b]), spot| {
        let uv = spot.mix(|i| mesh.vertices[i].uv);
        let texel = |of: &super::sheet::Sheet, level: usize| -> [u8; 4] {
            let side = of.width as usize >> level;
            let at = |v: f32| ((v.rem_euclid(1.) * side as f32) as usize).min(side - 1);
            let o = ((layer * side + at(uv[1])) * side + at(uv[0])) * 4;
            let l = &of.levels[level];
            [l[o], l[o + 1], l[o + 2], l[o + 3]]
        };
        let leaf = texel(&sheets.colour, *level);
        if f32::from(leaf[3]) < *least {
            return None;
        }
        let shape = texel(&sheets.shape, level.max(&1) - 1);
        let tint = spot.mix(|i| mesh.vertices[i].colour.map(f32::from));
        let normal = spot.mix(|i| mesh.vertices[i].normal.map(|v| f32::from(v) / 127.));
        let lean = [f32::from(shape[0]) / 127.5 - 1.004, f32::from(shape[1]) / 127.5 - 1.004];
        let n = unit([normal[0], normal[1], normal[2]]);
        Some(Seen {
            colour: std::array::from_fn(|k| linear[usize::from(leaf[k])] * linear[tint[k] as usize]),
            normal: unit(add(add(n, *t, lean[0] * 0.8), *b, lean[1] * 0.8)),
            open: tint[3] / 255. * f32::from(shape[3]) / 255.,
            through: normal[3] * f32::from(shape[2]) / 255.,
            rough: Layer::ALL[*layer].roughness(),
            glow: 0.,
            metal: 0.,
        })
    });
}
