//! Fixed grid, variable footprint. A patch may replace its four children
//! only after their odd vertices have collapsed onto its lattice.
use crate::{scene::Camera, terrain::Terrain};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec3Swizzles, Vec4};

pub const GRID: u32 = 32;
pub const MAX_PATCHES: usize = 2048;
const BASE: f32 = 4.;
const ROOT: u32 = 9;
const SPLIT: f32 = 1.55;
pub const MORPH_END: f32 = SPLIT * 2. - 0.01;
pub const MORPH_START: f32 = SPLIT + 1.02;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Patch {
    pub corner: [f32; 2],
    pub size: f32,
    pub level: f32,
}
pub struct Selection {
    pub patches: Vec<Patch>,
    pub culled: usize,
    pub levels: [usize; 10],
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            patches: Vec::with_capacity(MAX_PATCHES),
            culled: 0,
            levels: [0; 10],
        }
    }
}
struct Frame {
    eye: Vec3,
    max: Vec2,
    origin: Vec2,
    range: (f32, f32),
    planes: [Vec4; 6],
    detail: f32,
}
impl Selection {
    pub fn select(&mut self, t: &Terrain, c: &Camera, aspect: f32, quality: f32) {
        let m = c.matrix(aspect);
        let (x, y, z, w) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let frame = Frame {
            eye: c.pos,
            max: t.origin + t.extent(),
            origin: t.origin,
            range: t.range,
            planes: [w + x, w - x, w + y, w - y, w - z, z],
            detail: quality,
        };
        self.patches.clear();
        self.levels.fill(0);
        self.culled = 0;
        self.visit(&frame, frame.origin, ROOT);
        debug_assert!(self.patches.len() <= MAX_PATCHES);
    }
    fn visit(&mut self, f: &Frame, lo: Vec2, level: u32) {
        if lo.cmpge(f.max).any() {
            return;
        }
        let width = BASE * GRID as f32 * (1 << level) as f32;
        let hi = (lo + width).min(f.max);
        let low = Vec3::new(lo.x, f.range.0 - 16., lo.y) - f.eye;
        let high = Vec3::new(hi.x, f.range.1 + 16., hi.y) - f.eye;
        if f.planes.iter().any(|p| {
            let n = p.truncate();
            (low * n).max(high * n).element_sum() + p.w < 0.
        }) {
            self.culled += 1;
            return;
        }
        let gap = (f.eye.xz() - f.eye.xz().clamp(lo, hi)).abs().max_element();
        // Use the same vertical term everywhere, including in the shader.
        let metric = gap.max((f.eye.y - f.range.1).max(0.)) / f.detail;
        if level > 0 && metric < width * SPLIT {
            for d in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                self.visit(f, lo + d * (width * 0.5), level - 1);
            }
        } else {
            self.levels[level as usize] += 1;
            self.patches.push(Patch {
                corner: lo.to_array(),
                size: width,
                level: level as f32,
            });
        }
    }
}
/// Two consistently wound triangles per cell, vertices addressed by index in WGSL.
pub fn indices() -> Vec<u16> {
    let stride = (GRID + 1) as u16;
    let mut out = Vec::with_capacity((GRID * GRID * 6) as usize);
    for j in 0..GRID as u16 {
        for i in 0..GRID as u16 {
            let k = j * stride + i;
            out.extend([k, k + stride, k + 1, k + 1, k + stride, k + stride + 1]);
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lattice_fits_and_covers_map() {
        let indices = indices();
        assert_eq!(indices.len(), (GRID * GRID * 6) as usize);
        assert_eq!(*indices.iter().max().unwrap() as u32, (GRID + 1).pow(2) - 1);
        assert!((BASE * GRID as f32 * (1 << ROOT) as f32) >= 59712.);
    }
    #[test]
    fn coarse_edge_is_stable_while_fine_edge_finishes_morphing() {
        // At a parent split its farthest vertex is at most one width
        // farther away than its nearest point (quality >= 1).
        let split = std::hint::black_box(SPLIT);
        assert!(split + 1. < MORPH_START);
        assert!(split * 2. > MORPH_END);
    }
}
