//! Static survey compiler. At this scale the whole elevation field fits in
//! unified memory. No tile generation or file reads on the render thread.
use crate::world::{World, FINE};
use glam::{Vec2, Vec3};
use half::f16;
use rayon::prelude::*;

pub struct Terrain {
    pub origin: Vec2,
    pub dims: [usize; 2],
    pub heights: Vec<f32>,
    pub range: (f32, f32),
}
/// One-shot upload, consumed by the renderer. No CPU copy after initialization.
pub struct Atlas {
    pub dims: [usize; 2],
    // RGBA16F: world height, vegetation, water, settlement/farmland
    pub field: Vec<[f16; 4]>,
    // RGBA8: normal xz, east and west horizon elevation
    pub light: Vec<[u8; 4]>,
    /// Downstream direction at each river sample, neutral for lakes.
    pub flow: Vec<[u8; 2]>,
}
const STEP: f32 = FINE as f32;

impl Terrain {
    pub fn build(world: &World) -> (Self, Atlas) {
        let w = (world.width - 1) * 4 + 1;
        let h = (world.height - 1) * 4 + 1;
        let mut heights = vec![0.; w * h];
        heights.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
            for (i, v) in row.iter_mut().enumerate() {
                // Integer points on the fine grid need only the coarse interpolation and one residual.
                *v = world.grid_height(i, j);
            }
        });
        let mut water = vec![0f32; w * h];
        for lake in &world.lakes {
            for &[j, x0, x1] in &lake.rows {
                if j as usize >= h {
                    continue;
                }
                for i in x0 as usize..=(x1 as usize).min(w - 1) {
                    let k = j as usize * w + i;
                    heights[k] = lake.level;
                    water[k] = 1.;
                }
            }
        }
        let mut flow = vec![[128u8; 2]; w * h];
        carve_rivers(world, &mut heights, &mut water, &mut flow, w, h);
        let mut field = vec![[f16::ZERO; 4]; w * h];
        field.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
            for (i, pixel) in row.iter_mut().enumerate() {
                let k = j * w + i;
                let (green, cultivated) = match world.cover(i, j) {
                    10 => (1., 0.),
                    20 => (0.57, 0.),
                    30 => (0.49, 0.),
                    40 => (0.54, 0.62),
                    45 => (0.74, 0.54),
                    50 => (0.24, 1.),
                    70 => (-1., 0.),
                    90 => (0.63, 0.),
                    100 => (0.18, 0.),
                    _ => (0.06, 0.),
                };
                *pixel = [heights[k], green, water[k], cultivated].map(f16::from_f32);
            }
        });
        drop(water);
        let mut light = vec![[0u8; 4]; w * h];
        // The sun follows an east-west arc. Precompute two horizon angles
        // once, instead of ray marching millions of terrain fragments per frame.
        light.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
            let line = &heights[j * w..][..w];
            for (i, pixel) in row.iter_mut().enumerate() {
                let k = j * w + i;
                let dx = line[i.saturating_sub(1)] - line[(i + 1).min(w - 1)];
                let dz = heights[j.saturating_sub(1) * w + i] - heights[(j + 1).min(h - 1) * w + i];
                let n = Vec3::new(dx, 2. * STEP, dz).normalize();
                let mut east = 0f32;
                let mut west = 0f32;
                for d in [
                    1, 2, 3, 5, 8, 12, 18, 27, 40, 60, 90, 135, 200, 300, 450, 675,
                ] {
                    let inv = 1. / (d as f32 * STEP);
                    if i + d < w {
                        east = east.max((line[i + d] - line[i]) * inv);
                    }
                    if i >= d {
                        west = west.max((line[i - d] - line[i]) * inv);
                    }
                }
                *pixel = [
                    n.x * 0.5 + 0.5,
                    n.z * 0.5 + 0.5,
                    east.atan() * 0.63661975,
                    west.atan() * 0.63661975,
                ]
                .map(|v| (v * 255. + 0.5) as u8);
                debug_assert!(heights[k].is_finite());
            }
        });
        let range = heights
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &v| {
                (l.min(v), h.max(v))
            });
        (
            Self {
                origin: world.origin,
                dims: [w, h],
                heights,
                range,
            },
            Atlas {
                dims: [w, h],
                field,
                light,
                flow,
            },
        )
    }
    pub fn extent(&self) -> Vec2 {
        Vec2::new((self.dims[0] - 1) as f32, (self.dims[1] - 1) as f32) * STEP
    }
    pub fn height(&self, at: Vec2) -> f32 {
        let f = (at - self.origin).clamp(Vec2::ZERO, self.extent()) / STEP;
        let [w, h] = self.dims;
        let (i, j) = ((f.x as usize).min(w - 2), (f.y as usize).min(h - 2));
        let (a, b) = (f.x - i as f32, f.y - j as f32);
        let row = |k: usize| self.heights[k] * (1. - a) + self.heights[k + 1] * a;
        row(j * w + i) * (1. - b) + row((j + 1) * w + i) * b
    }
}

/// Bake channels into the survey grid. A visual approximation at 16 m,
/// not a collision surface. Leave tiny seasonal streams out of this scale.
fn carve_rivers(
    world: &World,
    heights: &mut [f32],
    water: &mut [f32],
    flow: &mut [[u8; 2]],
    w: usize,
    h: usize,
) {
    for r in &world.rivers {
        let sign = if r.level[0] >= r.level[r.level.len() - 1] {
            1.
        } else {
            -1.
        };
        for k in 1..r.x.len() {
            let radius = r.half[k];
            if radius < 1.5 {
                continue;
            }
            let at = |i: usize| (Vec2::new(r.x[i], r.z[i]) - world.origin) / STEP;
            let (a, b) = (at(k - 1), at(k));
            let ab = b - a;
            let direction = ab.normalize_or_zero() * sign;
            let rate = ((r.level[k] - r.level[k - 1]).abs() / (ab.length() * STEP).max(1.) * 5.
                + 0.65)
                .min(1.);
            let velocity = (direction * rate * 127. + Vec2::splat(128.))
                .round()
                .to_array()
                .map(|v| v as u8);
            let inv = 1. / ab.length_squared().max(1e-5);
            let span = Vec2::splat(radius / STEP + 1.35);
            let lo = (a.min(b) - span).max(Vec2::ZERO).as_uvec2();
            let hi = (a.max(b) + span).as_uvec2();
            for y in lo.y as usize..=(hi.y as usize).min(h - 1) {
                for x in lo.x as usize..=(hi.x as usize).min(w - 1) {
                    let v = Vec2::new(x as f32, y as f32) - a;
                    let u = (v.dot(ab) * inv).clamp(0., 1.);
                    let d = (v - ab * u).length() * STEP - radius;
                    let i = y * w + x;
                    let mask = (0.68 - d / STEP).clamp(0., 1.);
                    if mask > water[i] {
                        let level = r.level[k - 1] * (1. - u) + r.level[k] * u;
                        let rate = (mask - water[i]) / (1. - water[i]);
                        heights[i] += (level - heights[i]) * rate;
                        water[i] = mask;
                        flow[i] = velocity;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::River;

    #[test]
    fn currents_flow_downhill_in_either_survey_order_and_leave_lakes_still() {
        let mut world = World::load(include_bytes!("../assets/himachal.world")).unwrap();
        world.origin = Vec2::ZERO;
        for reversed in [false, true] {
            let (x, level) = if reversed {
                (vec![64., 0.], vec![4., 12.])
            } else {
                (vec![0., 64.], vec![12., 4.])
            };
            world.rivers = vec![River {
                name: "Test stream".into(),
                x,
                z: vec![16., 16.],
                level,
                half: vec![8., 8.],
                bed: vec![2., 2.],
            }];
            let mut heights = [18.; 15];
            let mut water = [0.; 15];
            let mut flow = [[128; 2]; 15];
            water[8] = 1.;
            carve_rivers(&world, &mut heights, &mut water, &mut flow, 5, 3);
            assert_eq!(flow[7], [255, 128]);
            assert_eq!(heights[7], 8.);
            assert_eq!(flow[8], [128, 128]);
            assert_eq!(heights[8], 18.);
        }
    }
}
