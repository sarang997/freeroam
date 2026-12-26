//! Atlas's map of the whole world, made from the same survey as the ground under the wheels, so that roads, mountains and
//! physics agree. Also the shade that mountains throw across it.

use crate::core::{array_texture, Core, Mips, SHADE_SIDE};
use glam::{DVec2, Vec3};
use rayon::prelude::*;
use scenery::ground::painter::{paint, Brush};
use scenery::Picture;
use world::Land;

/// Metres between heights, which is what Atlas used, and between colours.
pub const STEP: f64 = 16.;
const PAINT: usize = 2;
/// Heights along one side of the blocks that are surveyed at once.
const BLOCK: usize = 64;

pub struct FarMap {
    pub corner: DVec2,
    pub across: usize,
    pub down: usize,
    /// Ground, or water where it is higher.
    pub heights: Vec<f32>,
    pub highest: f32,
}

pub struct FarViews {
    pub height: wgpu::TextureView,
    pub shape: wgpu::TextureView,
    pub colour: wgpu::TextureView,
    pub ground: wgpu::TextureView,
}

impl FarMap {
    pub fn new(core: &Core, land: &Land) -> (Self, FarViews) {
        let b = &land.bounds;
        let corner = DVec2::new(b.x0, b.z0);
        let across = ((b.x1 - b.x0) / STEP) as usize + 1;
        let down = ((b.z1 - b.z0) / STEP) as usize + 1;
        let mut heights = vec![0f32; across * down];
        let mut wet = vec![0u8; across * down];
        heights.par_chunks_mut(across * BLOCK).zip(wet.par_chunks_mut(across * BLOCK)).enumerate().for_each(|(row, (heights, wet))| {
            let mut s = world::Survey::default();
            for column in 0..across.div_ceil(BLOCK) {
                let (i0, j0) = (column * BLOCK, row * BLOCK);
                land.survey_into(&mut s, corner.x + i0 as f64 * STEP, corner.y + j0 as f64 * STEP, STEP, BLOCK, STEP, &[]);
                for j in 0..heights.len() / across {
                    for i in 0..BLOCK.min(across - i0) {
                        let k = j * BLOCK + i;
                        let depth = s.water[k] - s.height[k];
                        heights[j * across + i0 + i] = s.height[k].max(s.water[k]);
                        wet[j * across + i0 + i] = ((depth * 0.6 + 0.35).clamp(0., 1.) * 255.) as u8;
                    }
                }
            }
        });
        let highest = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let map = Self { corner, across, down, heights, highest };

        let shape: Vec<u8> = (0..across * down)
            .into_par_iter()
            .flat_map_iter(|k| {
                let (i, j) = (k % across, k / across);
                let h = |i: usize, j: usize| map.heights[j.min(down - 1) * across + i.min(across - 1)];
                let (l, r, u, d) = (h(i.saturating_sub(1), j), h(i + 1, j), h(i, j.saturating_sub(1)), h(i, j + 1));
                let n = Vec3::new(l - r, 2. * STEP as f32, u - d).normalize();
                let curve = (l + r + u + d - 4. * h(i, j)) / STEP as f32;
                let open = (0.62 + 0.3 / (1. + curve.max(0.) * 1.6) - curve.min(0.) * 0.2).min(1.);
                // Without a little noise the steps of a byte would show under a low sun.
                let grain = world::hash2(i as i32, j as i32, 77) as f32 - 0.5;
                let byte = |v: f32| (v * 255. + 0.5 + grain).clamp(0., 255.) as u8;
                [byte(n.x * 0.5 + 0.5), byte(n.z * 0.5 + 0.5), byte(open), wet[k]]
            })
            .collect();

        let (wide, high) = (across / PAINT + 1, down / PAINT + 1);
        let step = STEP * PAINT as f64;
        let rows: Vec<(Vec<u8>, Vec<u8>)> = (0..high.div_ceil(BLOCK))
            .into_par_iter()
            .map(|row| {
                let tall = BLOCK.min(high - row * BLOCK);
                let (mut colour, mut ground) = (vec![0u8; wide * tall * 4], vec![0u8; wide * tall * 4]);
                let mut s = world::Survey::default();
                for column in 0..wide.div_ceil(BLOCK) {
                    let (i0, j0) = (column * BLOCK, row * BLOCK);
                    land.survey_into(&mut s, corner.x + (i0 as f64 - 1.) * step, corner.y + (j0 as f64 - 1.) * step, step, BLOCK + 2, step, &[]);
                    let painted = paint(land, &s, Brush { far: 1., lines: false, growing: false });
                    let count = BLOCK.min(wide - i0);
                    for j in 0..tall {
                        let (from, to) = (j * BLOCK, (j * wide + i0) * 4);
                        colour[to..to + count * 4].copy_from_slice(painted.colour[from..from + count].as_flattened());
                        ground[to..to + count * 4].copy_from_slice(painted.ground[from..from + count].as_flattened());
                    }
                }
                (colour, ground)
            })
            .collect();
        let (mut colour, mut ground) = (Vec::with_capacity(wide * high * 4), Vec::with_capacity(wide * high * 4));
        for (c, g) in rows {
            colour.extend(c);
            ground.extend(g);
        }

        let picture = |label: &str, width: usize, height: usize, srgb: bool, texels: Vec<u8>| {
            let p = Picture { width: width as u32, height: height as u32, layers: 1, srgb, texels };
            array_texture(&core.device, &core.queue, label, &p, Mips::Average)
        };
        let (texture, height) = crate::core::data_texture(&core.device, "far heights", wgpu::TextureFormat::R32Float, [across as u32, down as u32, 1], 1);
        super::upload(&core.queue, &texture, 0, 0, [across as u32, down as u32], 4, bytemuck::cast_slice(&map.heights));
        let views = FarViews {
            height,
            shape: picture("far shape", across, down, false, shape),
            colour: picture("far colour", wide, high, true, colour),
            ground: picture("far ground", wide, high, false, ground),
        };
        (map, views)
    }

    pub fn height(&self, at: DVec2) -> f32 {
        let f = ((at - self.corner) / STEP).clamp(DVec2::ZERO, DVec2::new((self.across - 1) as f64, (self.down - 1) as f64) - 1e-3);
        let (i, j) = (f.x as usize, f.y as usize);
        let (a, b) = ((f.x - i as f64) as f32, (f.y - j as f64) as f32);
        let k = j * self.across + i;
        let row = |k: usize| self.heights[k] * (1. - a) + self.heights[k + 1] * a;
        row(k) * (1. - b) + row(k + self.across) * b
    }

    /// Lowest and highest height within a square.
    pub fn range(&self, corner: DVec2, width: f64) -> (f32, f32) {
        let span = |from: f64, base: f64, count: usize| {
            let a = ((from - base) / STEP).max(0.) as usize;
            a.min(count)..((((from + width - base) / STEP).max(0.) as usize) + 1).min(count)
        };
        let (x, z) = (span(corner.x, self.corner.x, self.across), span(corner.y, self.corner.y, self.down));
        z.fold((f32::INFINITY, f32::NEG_INFINITY), |r, j| self.heights[j * self.across..][x.clone()].iter().fold(r, |(l, h), v| (l.min(*v), h.max(*v))))
    }

    /// Light from windows for the last channel of such a map. It changes with the place, but not with the sun.
    pub fn windows(land: &Land, middle: DVec2, step: f64) -> Vec<u8> {
        const SQUARE: f64 = 1024.;
        let side = SHADE_SIDE as usize;
        let corner = middle - side as f64 / 2. * step;
        let squares = |v: f64| (v / SQUARE).floor() as i32..=((v + side as f64 * step) / SQUARE).floor() as i32;
        let all: Vec<(i32, i32)> = squares(corner.y).flat_map(|j| squares(corner.x).map(move |i| (i, j))).collect();
        let homes: Vec<world::Home> = all
            .into_par_iter()
            .flat_map_iter(|(i, j)| {
                let mut out = vec![];
                world::homes_on(land, f64::from(i) * SQUARE, f64::from(j) * SQUARE, SQUARE, &mut out);
                out
            })
            .collect();
        let mut sum = vec![0f32; side * side];
        // A pool of light is some fifteen metres wide. Where samples lie farther apart, each holds its share of it.
        let soft = 9f64.max(step * 0.6);
        let strong = (9. / soft).powi(2) as f32;
        let reach = (soft * 3.2 / step).ceil() as i32;
        for h in &homes {
            let on = (DVec2::new(h.x, h.z) - corner) / step - 0.5;
            let (i, j) = (on.x.round() as i32, on.y.round() as i32);
            let power = strong * (0.45 + 0.14 * h.floors as f32) * if h.shop { 1.5 } else { 1. };
            for y in (j - reach).max(0)..=(j + reach).min(side as i32 - 1) {
                for x in (i - reach).max(0)..=(i + reach).min(side as i32 - 1) {
                    let far = (DVec2::new(x.into(), y.into()) - on).length() * step / soft;
                    sum[y as usize * side + x as usize] += power * (-far * far * 0.55).exp() as f32;
                }
            }
        }
        // The shader squares it, which keeps faint light smooth in so few steps.
        sum.into_iter().map(|v| ((1. - (-v).exp()).sqrt() * 255.) as u8).collect()
    }

    /// One shade map for `Renderer::write_shade`: shares of light from two places of the sun, and of open sky.
    pub fn shade(&self, middle: DVec2, step: f64, suns: [Vec3; 2]) -> Vec<u8> {
        let side = SHADE_SIDE as usize;
        let rays: Vec<(DVec2, f32)> = (0..8).map(|k| (DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_4), 0.)).collect();
        (0..side * side)
            .into_par_iter()
            .flat_map_iter(|k| {
                let at = middle + (DVec2::new((k % side) as f64, (k / side) as f64) + 0.5 - side as f64 / 2.) * step;
                let foot = self.height(at);
                let light = suns.map(|sun| {
                    if sun.y <= 0. {
                        return 0;
                    }
                    let flat = f64::from(sun.x.hypot(sun.z)).max(1e-4);
                    let (toward, rise) = (DVec2::new(sun.x.into(), sun.z.into()) / flat, f64::from(sun.y) / flat);
                    let (mut d, mut least) = (30f64, 1f64);
                    while d < 14_000. {
                        let ray = f64::from(foot) + 3. + d * rise;
                        if ray > f64::from(self.highest) {
                            break;
                        }
                        least = least.min((ray - f64::from(self.height(at + toward * d))) / d);
                        if least < -0.01 {
                            break;
                        }
                        d *= 1.16;
                    }
                    // The sun is half a degree wide, and haze softens the rim further.
                    (((least + 0.006) / 0.022).clamp(0., 1.) * 255.) as u8
                });
                let closed: f32 = rays
                    .iter()
                    .map(|(d, _)| [40f64, 110., 280., 700., 1700.].map(|r| (self.height(at + *d * r) - foot) / r as f32).into_iter().fold(0f32, f32::max).atan().sin())
                    .sum();
                [light[0], light[1], ((1. - closed / 8.).clamp(0., 1.) * 255.) as u8, 0]
            })
            .collect()
    }
}
