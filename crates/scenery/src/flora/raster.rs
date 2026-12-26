//! Draws a mesh into plain memory, straight on and without perspective. The pictures of distant trees are made with it,
//! and so are the previews.
use super::space::{add, cross, dot, sub, unit, V3};
use crate::Mesh;

/// Where a picture is seen from.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub right: V3,
    pub up: V3,
    /// Toward the viewer.
    pub back: V3,
    /// The place in the middle of the picture, and pixels to a metre across and down.
    pub middle: V3,
    pub scale: [f32; 2],
}

impl View {
    /// From `turn` radians around the vertical, 0 for the front, and `rise` radians above level.
    pub fn from(turn: f32, rise: f32, middle: V3, scale: [f32; 2]) -> Self {
        let ((s, c), (sr, cr)) = (turn.sin_cos(), rise.sin_cos());
        Self { right: [c, 0., -s], up: [-s * sr, cr, -c * sr], back: [s * cr, sr, c * cr], middle, scale }
    }
}

/// What is seen at one spot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// Linear light.
    pub colour: V3,
    pub normal: V3,
    pub open: f32,
    pub through: f32,
    pub rough: f32,
    pub glow: f32,
    pub metal: f32,
}

/// A picture as it is being drawn.
pub struct Film {
    pub width: usize,
    pub height: usize,
    /// Metres toward the viewer from the middle, or minus infinity where nothing is.
    pub depth: Vec<f32>,
    pub seen: Vec<Seen>,
}

/// One spot of a triangle: shares of its three corners.
pub struct Spot {
    pub corners: [usize; 3],
    pub shares: [f32; 3],
}

impl Spot {
    pub fn mix<const N: usize>(&self, of: impl Fn(usize) -> [f32; N]) -> [f32; N] {
        let v = self.corners.map(of);
        std::array::from_fn(|k| v[0][k] * self.shares[0] + v[1][k] * self.shares[1] + v[2][k] * self.shares[2])
    }
}

impl Film {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, depth: vec![f32::NEG_INFINITY; width * height], seen: vec![Seen::default(); width * height] }
    }

    pub fn clear(&mut self) {
        self.depth.fill(f32::NEG_INFINITY);
    }

    /// Draws both sides of every triangle. `place` gives the place of a corner. `begin` looks at a whole triangle, given
    /// pixels to a metre, and `look` at each spot of it that is not hidden, and may leave it clear.
    pub fn draw<T>(&mut self, view: &View, mesh: &Mesh, place: impl Fn(usize) -> V3, begin: impl Fn([usize; 3], f32) -> T, look: impl Fn(&T, &Spot) -> Option<Seen>) {
        let at: Vec<V3> = (0..mesh.vertices.len())
            .map(|i| {
                let p = sub(place(i), view.middle);
                [self.width as f32 / 2. + dot(p, view.right) * view.scale[0], self.height as f32 / 2. - dot(p, view.up) * view.scale[1], dot(p, view.back)]
            })
            .collect();
        for t in mesh.indices.chunks_exact(3) {
            let corners = [t[0] as usize, t[1] as usize, t[2] as usize];
            let [a, b, c] = corners.map(|i| at[i]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area.abs() < 1e-3 {
                continue;
            }
            let low = |k: usize| (a[k].min(b[k]).min(c[k]) - 0.5).ceil().max(0.) as usize;
            let high = |k: usize, most: usize| ((a[k].max(b[k]).max(c[k]) - 0.5).floor() + 1.).clamp(0., most as f32) as usize;
            let triangle = begin(corners, area);
            for y in low(1)..high(1, self.height) {
                for x in low(0)..high(0, self.width) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let sb = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area;
                    let sc = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
                    let sa = 1. - sb - sc;
                    if sa < 0. || sb < 0. || sc < 0. {
                        continue;
                    }
                    let z = a[2] * sa + b[2] * sb + c[2] * sc;
                    let o = y * self.width + x;
                    if z <= self.depth[o] {
                        continue;
                    }
                    if let Some(seen) = look(&triangle, &Spot { corners, shares: [sa, sb, sc] }) {
                        self.depth[o] = z;
                        self.seen[o] = seen;
                    }
                }
            }
        }
    }
}

/// The directions in which U and V grow across a triangle, one long.
pub fn tangents(p: [V3; 3], uv: [[f32; 2]; 3]) -> [V3; 2] {
    let (e, f) = (sub(p[1], p[0]), sub(p[2], p[0]));
    let (a, b) = ([uv[1][0] - uv[0][0], uv[1][1] - uv[0][1]], [uv[2][0] - uv[0][0], uv[2][1] - uv[0][1]]);
    let det = a[0] * b[1] - a[1] * b[0];
    if det.abs() < 1e-12 {
        let n = unit(cross(e, f));
        let u = unit(e);
        return [u, cross(n, u)];
    }
    let u = add(e.map(|v| v * b[1]), f, -a[1]);
    let v = add(f.map(|v| v * a[0]), e, -b[0]);
    [unit(u.map(|c| c / det)), unit(v.map(|c| c / det))]
}
