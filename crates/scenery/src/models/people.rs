//! One human body, with everything that anybody may wear or hold on it. Each part has a number, and whoever draws a person
//! says which parts are there. So a cook, a grandmother and a lorry driver are one mesh, and any number of them one draw.
//!
//! It stands 1.7 m tall with its arms down, looks along +Z and has its left hand at +X. Every corner belongs to one or two
//! bones, and `render::people` moves those.
use crate::mesh::{Mesh, Vertex};
use std::f32::consts::TAU;

/// The bones, in the order in which a pose lists them.
pub mod bone {
    pub const HIPS: u32 = 0;
    pub const CHEST: u32 = 1;
    pub const HEAD: u32 = 2;
    /// Upper arm and forearm, left and right.
    pub const ARM: [u32; 2] = [3, 5];
    pub const FORE: [u32; 2] = [4, 6];
    pub const THIGH: [u32; 2] = [7, 9];
    pub const SHIN: [u32; 2] = [8, 10];
    /// Whatever the right hand holds. It stays upright.
    pub const HELD: u32 = 11;
    pub const COUNT: usize = 12;
}

/// Where the joints are while it stands with its arms down. Left ones; the right ones have the opposite `x`.
pub mod joint {
    pub const WAIST: [f32; 3] = [0., 0.97, 0.];
    pub const NECK: [f32; 3] = [0., 1.455, -0.008];
    pub const SHOULDER: [f32; 3] = [0.178, 1.395, -0.005];
    pub const ELBOW: [f32; 3] = [0.198, 1.125, -0.005];
    pub const WRIST: [f32; 3] = [0.203, 0.875, -0.005];
    pub const HIP: [f32; 3] = [0.088, 0.91, 0.];
    pub const KNEE: [f32; 3] = [0.09, 0.495, 0.];
    pub const ANKLE: [f32; 3] = [0.092, 0.08, 0.];
}

/// Parts that not everybody has. Bit 0 is the body itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Part {
    Body = 0,
    /// The lower half of a long shirt.
    Kurta = 1,
    ShortHair = 2,
    LongHair = 3,
    /// The round cap of Himachal, with its coloured band.
    Topi = 4,
    Beard = 5,
    Scarf = 6,
    Shawl = 7,
    Vest = 8,
    Glass = 9,
    Plate = 10,
    Kettle = 11,
    Apron = 12,
    Moustache = 13,
    Turban = 14,
    Ladle = 15,
    WoolCap = 16,
    Phone = 17,
}

impl Part {
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// What gives a corner its colour, times the colour of the corner.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Dye {
    Own = 0,
    Skin = 1,
    Top = 2,
    Bottom = 3,
    Hair = 4,
    Extra = 5,
    Steel = 6,
}

/// How finely it is made: corners around a limb, and whether it has a face and fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fineness {
    Close,
    Near,
    Far,
}

impl Fineness {
    pub const ALL: [Self; 3] = [Self::Close, Self::Near, Self::Far];
    const fn sides(self) -> usize {
        match self {
            Self::Close => 12,
            Self::Near => 8,
            Self::Far => 5,
        }
    }
}

/// One ring of a tube: its middle, its half width and half depth, and how much of the second bone moves it.
#[derive(Clone, Copy)]
struct Ring {
    at: [f32; 3],
    r: [f32; 2],
    w: f32,
}

const fn ring(at: [f32; 3], r: [f32; 2], w: f32) -> Ring {
    Ring { at, r, w }
}

struct Tailor {
    mesh: Mesh,
    sides: usize,
    part: Part,
    dye: Dye,
    tint: [u8; 3],
}

/// Half width, half depth and middle of a head at a height.
fn head_at(y: f32) -> [f32; 3] {
    const TABLE: [[f32; 4]; 9] = [
        [1.468, 0.036, 0.042, 0.022], [1.485, 0.045, 0.056, 0.018], [1.51, 0.058, 0.074, 0.011], [1.55, 0.0685, 0.087, 0.005], [1.6, 0.0745, 0.0935, 0.],
        [1.65, 0.0735, 0.092, -0.004], [1.69, 0.063, 0.079, -0.006], [1.717, 0.044, 0.055, -0.007], [1.735, 0.004, 0.005, -0.007],
    ];
    let k = TABLE.iter().position(|t| t[0] >= y).unwrap_or(8).clamp(1, 8);
    let (a, b) = (TABLE[k - 1], TABLE[k]);
    let t = ((y - a[0]) / (b[0] - a[0])).clamp(0., 1.);
    [1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

impl Tailor {
    fn wear(&mut self, part: Part, dye: Dye, tint: [u8; 3]) {
        (self.part, self.dye, self.tint) = (part, dye, tint);
    }

    fn corner(&mut self, p: [f32; 3], bones: [u32; 2], w: f32, open: f32) -> u32 {
        let material = bones[0] | bones[1] << 4 | (self.dye as u32) << 8 | (self.part as u32) << 12;
        let [r, g, b] = self.tint;
        self.mesh.vertices.push(Vertex::new(p, [0., 1., 0.], [w, p[1]], [r, g, b, (open * 255.) as u8], material));
        self.mesh.vertices.len() as u32 - 1
    }

    /// Joins rows of corners that go around something, and closes its ends.
    fn skin(&mut self, first: u32, rows: usize, sides: usize, caps: [bool; 2]) {
        let at = |row: usize, k: usize| first + (row * sides + k % sides) as u32;
        let from = self.mesh.indices.len();
        for row in 0..rows - 1 {
            for k in 0..sides {
                self.mesh.indices.extend([at(row, k), at(row, k + 1), at(row + 1, k + 1), at(row, k), at(row + 1, k + 1), at(row + 1, k)]);
            }
        }
        for (cap, row) in caps.into_iter().zip([0, rows - 1]) {
            if cap {
                for k in 1..sides - 1 {
                    let (a, b, c) = (at(row, 0), at(row, k), at(row, k + 1));
                    self.mesh.indices.extend(if row == 0 { [a, c, b] } else { [a, b, c] });
                }
            }
        }
        self.smooth(first, from);
    }

    /// Gives the corners from `first` on the mean direction of the faces from `from` on, which are turned outward.
    fn smooth(&mut self, first: u32, from: usize) {
        let place = |i: u32| self.mesh.vertices[i as usize].position;
        let less = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let mut sums = vec![[0f32; 3]; self.mesh.vertices.len() - first as usize];
        for t in self.mesh.indices[from..].chunks(3) {
            let (e, g) = (less(place(t[1]), place(t[0])), less(place(t[2]), place(t[0])));
            let n = [e[1] * g[2] - e[2] * g[1], e[2] * g[0] - e[0] * g[2], e[0] * g[1] - e[1] * g[0]];
            for &i in t {
                (0..3).for_each(|k| sums[(i - first) as usize][k] += n[k]);
            }
        }
        for (v, n) in self.mesh.vertices[first as usize..].iter_mut().zip(sums) {
            v.normal = crate::mesh::pack_normal(if n == [0.; 3] { [0., 1., 0.] } else { n });
        }
    }

    /// An upright tube from its lowest ring to its highest.
    fn tube(&mut self, rings: &[Ring], bones: [u32; 2], caps: [bool; 2]) {
        self.tube_by(rings, caps, |_, w| (bones, w));
    }

    fn tube_by(&mut self, rings: &[Ring], caps: [bool; 2], bones: impl Fn([f32; 3], f32) -> ([u32; 2], f32)) {
        let sides = self.sides;
        let first = self.mesh.vertices.len() as u32;
        for r in rings {
            for k in 0..sides {
                let (sn, cs) = (k as f32 / sides as f32 * TAU).sin_cos();
                let p = [r.at[0] + sn * r.r[0], r.at[1], r.at[2] + cs * r.r[1]];
                let (b, w) = bones(p, r.w);
                self.corner(p, b, w, 0.94);
            }
        }
        self.skin(first, rings.len(), sides, caps);
    }

    /// A tube along Z, for shoes.
    fn along(&mut self, rings: &[Ring], bones: [u32; 2]) {
        let sides = self.sides.min(8);
        let first = self.mesh.vertices.len() as u32;
        for r in rings {
            for k in 0..sides {
                let (sn, cs) = (k as f32 / sides as f32 * TAU).sin_cos();
                // Soles are flat.
                self.corner([r.at[0] - sn * r.r[0], (r.at[1] + cs * r.r[1]).max(0.004), r.at[2]], bones, r.w, 0.8);
            }
        }
        self.skin(first, rings.len(), sides, [true, true]);
    }

    /// A shell around the head, down to `front` above the brow and `back` at the nape, `loose` times as wide as the head.
    fn shell(&mut self, front: f32, back: f32, loose: f32, top: f32) {
        let sides = self.sides;
        let rows = if sides > 5 { 5 } else { 3 };
        let first = self.mesh.vertices.len() as u32;
        for row in 0..rows {
            let t = row as f32 / (rows - 1) as f32;
            for k in 0..sides {
                let (sn, cs) = (k as f32 / sides as f32 * TAU).sin_cos();
                // The hairline stays high until past the temples.
                let low = back + (front - back) * ((cs + 0.55) / 1.1).clamp(0., 1.);
                let y = low + (1.7355 - low) * (1. - (1. - t) * (1. - t));
                let [w, d, z] = head_at(y);
                let wide = if t > 0.99 { 0.2 } else { 1. };
                self.corner([sn * w * loose * wide, y + (loose - 1.) * 0.09 * t + top * t, z + cs * d * loose * wide], [bone::HEAD; 2], 0., 0.95);
            }
        }
        self.skin(first, rows, sides, [false, true]);
    }

    fn cube(&mut self, [x, y, z]: [f32; 3], [w, h, d]: [f32; 3], bone: u32) {
        for (n, u, v) in [([1., 0., 0.], [0., 0., -1.], [0., 1., 0.]), ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]), ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]), ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]), ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.]), ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.])] {
            let (first, from) = (self.mesh.vertices.len() as u32, self.mesh.indices.len());
            for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let q: [f32; 3] = std::array::from_fn(|i| (n[i] + u[i] * a + v[i] * b) * [w, h, d][i] / 2. + [x, y, z][i]);
                self.corner(q, [bone; 2], 0., 0.9);
            }
            self.mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            self.smooth(first, from);
        }
    }
}

/// The body with all its clothes.
pub fn person(fineness: Fineness) -> Mesh {
    use bone::*;
    let mut t = Tailor { mesh: Mesh::default(), sides: fineness.sides(), part: Part::Body, dye: Dye::Top, tint: [255; 3] };
    let (close, far) = (fineness == Fineness::Close, fineness == Fineness::Far);

    // Trunk, a little flat, wider at the shoulders than at the waist.
    let trunk = [
        ring([0., 0.845, 0.], [0.184, 0.13], 0.), ring([0., 0.93, -0.002], [0.17, 0.122], 0.), ring([0., 1.03, 0.], [0.15, 0.108], 0.6), ring([0., 1.14, 0.004], [0.158, 0.112], 1.), ring([0., 1.27, 0.004], [0.18, 0.12], 1.),
        ring([0., 1.355, -0.004], [0.186, 0.11], 1.), ring([0., 1.405, -0.008], [0.158, 0.09], 1.), ring([0., 1.432, -0.011], [0.104, 0.072], 1.), ring([0., 1.462, -0.012], [0.054, 0.058], 1.),
    ];
    t.tube(&trunk, [HIPS, CHEST], [true, false]);

    for s in 0..2 {
        let x = [1f32, -1.][s];
        t.wear(Part::Body, Dye::Top, [255; 3]);
        let (a, f) = (ARM[s], FORE[s]);
        // Sleeves, from the shoulder down to the cuff: rings go up, so that all faces look out.
        t.tube(
            &[
                ring([x * 0.203, 0.885, -0.004], [0.031, 0.034], 1.), ring([x * 0.202, 0.99, -0.004], [0.037, 0.039], 1.), ring([x * 0.2, 1.085, -0.005], [0.042, 0.045], 0.85), ring([x * 0.198, 1.125, -0.005], [0.043, 0.046], 0.5),
                ring([x * 0.196, 1.165, -0.005], [0.045, 0.048], 0.15), ring([x * 0.19, 1.28, -0.005], [0.049, 0.054], 0.), ring([x * 0.18, 1.355, -0.006], [0.05, 0.057], 0.), ring([x * 0.166, 1.4, -0.007], [0.038, 0.046], 0.), ring([x * 0.146, 1.422, -0.008], [0.016, 0.026], 0.),
            ],
            [a, f],
            [true, true],
        );
        t.wear(Part::Body, Dye::Skin, [255; 3]);
        t.tube(&[ring([x * 0.2, 0.752, 0.012], [0.008, 0.02], 0.), ring([x * 0.202, 0.785, 0.008], [0.013, 0.036], 0.), ring([x * 0.204, 0.835, 0.], [0.017, 0.042], 0.), ring([x * 0.203, 0.888, -0.004], [0.021, 0.026], 0.)], [f; 2], [true, false]);
        if !far {
            t.tube(&[ring([x * 0.194, 0.795, 0.052], [0.008, 0.01], 0.), ring([x * 0.196, 0.825, 0.046], [0.011, 0.013], 0.), ring([x * 0.2, 0.86, 0.022], [0.012, 0.014], 0.)], [f; 2], [true, false]);
        }
        // Trousers and shoes.
        t.wear(Part::Body, Dye::Bottom, [255; 3]);
        let (h, k) = (THIGH[s], SHIN[s]);
        t.tube_by(
            &[
                ring([x * 0.092, 0.075, -0.002], [0.05, 0.054], 1.), ring([x * 0.092, 0.2, -0.008], [0.052, 0.058], 1.), ring([x * 0.091, 0.36, -0.008], [0.06, 0.066], 1.), ring([x * 0.09, 0.455, 0.], [0.06, 0.064], 0.9), ring([x * 0.09, 0.495, 0.002], [0.062, 0.066], 0.5),
                ring([x * 0.09, 0.535, 0.002], [0.064, 0.068], 0.1), ring([x * 0.089, 0.68, 0.], [0.075, 0.082], 0.), ring([x * 0.084, 0.83, -0.002], [0.083, 0.098], 0.), ring([x * 0.078, 0.915, -0.004], [0.08, 0.1], -0.5),
            ],
            [true, true],
            // The uppermost ring stays halfway with the hips.
            |_, w| if w < 0. { ([h, HIPS], 0.5) } else { ([h, k], w) },
        );
        t.wear(Part::Body, Dye::Own, [62, 46, 36]);
        t.along(&[ring([x * 0.093, 0.035, -0.078], [0.026, 0.032], 0.), ring([x * 0.094, 0.045, -0.04], [0.038, 0.046], 0.), ring([x * 0.096, 0.042, 0.045], [0.042, 0.043], 0.), ring([x * 0.098, 0.03, 0.12], [0.045, 0.03], 0.), ring([x * 0.098, 0.022, 0.172], [0.03, 0.018], 0.)], [k; 2]);
    }

    // Neck and head.
    t.wear(Part::Body, Dye::Skin, [255; 3]);
    t.tube(&[ring([0., 1.41, -0.012], [0.054, 0.056], 0.), ring([0., 1.455, -0.008], [0.046, 0.05], 0.5), ring([0., 1.515, 0.], [0.043, 0.05], 1.)], [CHEST, HEAD], [false, true]);
    let heights: &[f32] = if far { &[1.468, 1.52, 1.6, 1.68, 1.735] } else { &[1.468, 1.485, 1.51, 1.55, 1.6, 1.65, 1.69, 1.717, 1.735] };
    let skull: Vec<Ring> = heights.iter().map(|&y| { let [w, d, z] = head_at(y); ring([0., y, z], [w, d], 0.) }).collect();
    t.tube(&skull, [HEAD; 2], [true, true]);
    if !far {
        t.tube(&[ring([0., 1.553, 0.092], [0.013, 0.016], 0.), ring([0., 1.566, 0.095], [0.014, 0.02], 0.), ring([0., 1.612, 0.09], [0.007, 0.008], 0.)], [HEAD; 2], [true, true]);
        for x in [1., -1.] {
            t.wear(Part::Body, Dye::Skin, [240, 226, 218]);
            t.tube(&[ring([x * 0.074, 1.562, -0.004], [0.006, 0.01], 0.), ring([x * 0.079, 1.592, -0.008], [0.008, 0.019], 0.), ring([x * 0.076, 1.617, -0.008], [0.005, 0.011], 0.)], [HEAD; 2], [true, true]);
            if close {
                t.wear(Part::Body, Dye::Own, [204, 192, 180]);
                t.cube([x * 0.03, 1.603, 0.0845], [0.022, 0.0085, 0.008], HEAD);
                t.wear(Part::Body, Dye::Own, [38, 26, 20]);
                t.cube([x * 0.03, 1.603, 0.0862], [0.0115, 0.0095, 0.008], HEAD);
            } else {
                t.wear(Part::Body, Dye::Own, [44, 32, 26]);
                t.cube([x * 0.03, 1.603, 0.085], [0.022, 0.01, 0.008], HEAD);
            }
            t.wear(Part::Body, Dye::Hair, [255; 3]);
            t.cube([x * 0.031, 1.624, 0.0855], [0.034, 0.007, 0.01], HEAD);
        }
        t.wear(Part::Body, Dye::Skin, [196, 128, 118]);
        t.cube([0., 1.527, 0.0868], [0.036, 0.0065, 0.006], HEAD);
    }

    // --- What some of them wear -------------------------------------------------------------------------------------
    t.wear(Part::Kurta, Dye::Top, [255; 3]);
    let skirt = [ring([0., 0.575, 0.004], [0.198, 0.16], 1.), ring([0., 0.68, 0.004], [0.192, 0.152], 1.), ring([0., 0.8, 0.002], [0.18, 0.138], 1.), ring([0., 0.9, 0.], [0.184, 0.133], 0.35), ring([0., 1.0, 0.], [0.157, 0.114], 0.)];
    t.tube_by(&skirt, [false, false], |p, w| if w > 0.9 { ([THIGH[0], THIGH[1]], (0.5 - p[0] / 0.17).clamp(0., 1.)) } else { ([HIPS, THIGH[usize::from(p[0] < 0.)]], w) });
    // Seen from below too.
    t.tube_by(&skirt.map(|r| ring(r.at, [-r.r[0] * 0.985, r.r[1] * 0.985], r.w)), [false, false], |p, w| if w > 0.9 { ([THIGH[0], THIGH[1]], (0.5 - p[0] / 0.17).clamp(0., 1.)) } else { ([HIPS, THIGH[usize::from(p[0] < 0.)]], w) });

    t.wear(Part::Vest, Dye::Extra, [255; 3]);
    let wider = |k: f32, r: &Ring| ring(r.at, [r.r[0] * k, r.r[1] * k], r.w);
    let vest: Vec<Ring> = trunk[1..8].iter().map(|r| wider(1.075, r)).collect();
    t.tube(&vest, [HIPS, CHEST], [false, false]);

    t.wear(Part::Apron, Dye::Own, [214, 206, 188]);
    let (w, z) = (0.15, 0.124);
    for (a, b, bones) in [([0.93, 1.27], [w, 0.095], [CHEST; 2]), ([0.62, 0.93], [0.19, w], [HIPS; 2])] {
        let (first, from) = (t.mesh.vertices.len() as u32, t.mesh.indices.len());
        for (x, y) in [(-b[0], a[0]), (b[0], a[0]), (b[1], a[1]), (-b[1], a[1])] {
            t.corner([x, y, z + if y < 0.7 { 0.03 } else { 0.012 }], bones, 0., 0.95);
        }
        t.mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        t.smooth(first, from);
    }

    t.wear(Part::ShortHair, Dye::Hair, [255; 3]);
    t.shell(1.668, 1.53, 1.075, 0.);
    t.wear(Part::LongHair, Dye::Hair, [255; 3]);
    t.shell(1.68, 1.49, 1.09, 0.);
    // A plait down the back.
    t.tube(&[ring([0., 1.12, -0.135], [0.012, 0.012], 0.), ring([0., 1.2, -0.138], [0.022, 0.02], 0.), ring([0., 1.36, -0.125], [0.026, 0.024], 0.), ring([0., 1.52, -0.09], [0.038, 0.03], 1.), ring([0., 1.58, -0.075], [0.03, 0.02], 1.)], [CHEST, HEAD], [true, true]);

    // The cap sits straight, with its band in front.
    let cap = |y: f32, k: f32| { let [w, d, z] = head_at(1.655); ring([0., y, z], [w * k, d * k], 0.) };
    t.wear(Part::Topi, Dye::Own, [150, 142, 132]);
    t.tube(&[cap(1.662, 1.1), cap(1.742, 1.06), cap(1.762, 0.98), cap(1.766, 0.4)], [HEAD; 2], [false, true]);
    t.wear(Part::Topi, Dye::Extra, [255; 3]);
    t.tube(&[cap(1.67, 1.125), cap(1.728, 1.105)], [HEAD; 2], [false, false]);
    t.wear(Part::WoolCap, Dye::Extra, [255; 3]);
    t.shell(1.652, 1.545, 1.13, 0.015);
    t.wear(Part::Turban, Dye::Extra, [255; 3]);
    t.tube(&[cap(1.645, 1.08), cap(1.672, 1.36), cap(1.705, 1.42), cap(1.74, 1.25), cap(1.768, 0.75), cap(1.775, 0.2)], [HEAD; 2], [false, true]);

    t.wear(Part::Beard, Dye::Hair, [255; 3]);
    let beard: Vec<Ring> = [1.452, 1.485, 1.52, 1.552].into_iter().map(|y: f32| { let [w, d, z] = head_at(y.max(1.475)); ring([0., y, z + 0.012], [w * 1.03, d * if y < 1.46 { 0.7 } else { 1.0 }], 0.) }).collect();
    t.tube(&beard, [HEAD; 2], [true, false]);
    t.wear(Part::Moustache, Dye::Hair, [255; 3]);
    if !far { t.cube([0., 1.54, 0.089], [0.056, 0.011, 0.014], HEAD); }

    // Cloth over the head that falls on the shoulders.
    t.wear(Part::Scarf, Dye::Extra, [255; 3]);
    t.shell(1.69, 1.47, 1.16, 0.);
    t.tube(&[ring([0., 1.2, -0.05], [0.178, 0.112], 0.), ring([0., 1.32, -0.03], [0.2, 0.116], 0.), ring([0., 1.405, -0.02], [0.17, 0.1], 0.), ring([0., 1.46, -0.018], [0.088, 0.085], 0.6), ring([0., 1.52, -0.02], [0.084, 0.092], 1.)], [CHEST, HEAD], [false, false]);
    t.wear(Part::Shawl, Dye::Extra, [255; 3]);
    t.tube(&[ring([0., 0.96, 0.], [0.225, 0.165], 0.35), ring([0., 1.1, 0.], [0.24, 0.165], 1.), ring([0., 1.28, -0.002], [0.245, 0.152], 1.), ring([0., 1.39, -0.006], [0.212, 0.122], 1.), ring([0., 1.45, -0.012], [0.095, 0.08], 1.)], [HIPS, CHEST], [false, false]);

    // --- What the right hand holds, around its grip -------------------------------------------------------------------
    if far {
        return t.mesh;
    }
    t.sides = t.sides.min(9);
    t.wear(Part::Glass, Dye::Own, [186, 122, 66]);
    t.tube(&[ring([0., -0.045, 0.], [0.026, 0.026], 0.), ring([0., 0.028, 0.], [0.032, 0.032], 0.)], [HELD; 2], [true, true]);
    t.wear(Part::Glass, Dye::Own, [222, 230, 226]);
    t.tube(&[ring([0., 0.028, 0.], [0.0325, 0.0325], 0.), ring([0., 0.05, 0.], [0.034, 0.034], 0.)], [HELD; 2], [false, false]);
    t.wear(Part::Plate, Dye::Steel, [214, 214, 208]);
    t.tube(&[ring([0., -0.005, 0.07], [0.105, 0.105], 0.), ring([0., 0.012, 0.07], [0.135, 0.135], 0.), ring([0., 0.004, 0.07], [0.12, 0.12], 0.)], [HELD; 2], [true, true]);
    t.wear(Part::Plate, Dye::Own, [232, 222, 196]);
    t.tube(&[ring([0.03, 0.004, 0.09], [0.055, 0.05], 0.), ring([0.03, 0.026, 0.09], [0.03, 0.028], 0.)], [HELD; 2], [false, true]);
    t.wear(Part::Plate, Dye::Own, [150, 70, 34]);
    t.tube(&[ring([-0.05, 0.004, 0.04], [0.035, 0.035], 0.), ring([-0.05, 0.02, 0.04], [0.033, 0.033], 0.)], [HELD; 2], [false, true]);
    t.wear(Part::Kettle, Dye::Steel, [206, 204, 196]);
    t.tube(&[ring([0., -0.25, 0.], [0.095, 0.095], 0.), ring([0., -0.2, 0.], [0.115, 0.115], 0.), ring([0., -0.12, 0.], [0.1, 0.1], 0.), ring([0., -0.08, 0.], [0.05, 0.05], 0.)], [HELD; 2], [true, true]);
    t.cube([0., 0., 0.], [0.02, 0.02, 0.14], HELD);
    for z in [-0.07, 0.07] {
        t.cube([0., -0.05, z], [0.012, 0.11, 0.012], HELD);
    }
    t.cube([0., -0.15, 0.13], [0.026, 0.05, 0.09], HELD);
    t.wear(Part::Ladle, Dye::Steel, [196, 194, 186]);
    t.cube([0., -0.09, 0.03], [0.014, 0.24, 0.014], HELD);
    t.tube(&[ring([0., -0.235, 0.04], [0.02, 0.02], 0.), ring([0., -0.2, 0.04], [0.042, 0.042], 0.)], [HELD; 2], [true, true]);
    t.wear(Part::Phone, Dye::Own, [26, 27, 32]);
    t.cube([0., 0.035, 0.012], [0.072, 0.145, 0.009], HELD);
    t.mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_has_human_proportions_and_faces_that_look_outward() {
        let [close, near, far] = Fineness::ALL.map(person);
        let count = |m: &Mesh| m.indices.len() / 3;
        println!("{} {} {} triangles", count(&close), count(&near), count(&far));
        assert!(count(&close) < 3800 && count(&near) < 2700 && count(&far) < 1200 && count(&far) * 2 < count(&close));
        for m in [&close, &near, &far] {
            let bare: Vec<_> = m.vertices.iter().filter(|v| v.material >> 12 == 0).collect();
            let top = bare.iter().map(|v| v.position[1]).fold(0f32, f32::max);
            assert!((1.7..1.76).contains(&top), "{top} m tall");
            assert!(m.vertices.iter().all(|v| v.material & 15 < 12 && v.material >> 4 & 15 < 12 && (0. ..=1.).contains(&v.uv[0])));
            // The trunk is the first tube, and everything on it looks away from its middle.
            let sides = if std::ptr::eq(m, &close) { 12 } else if std::ptr::eq(m, &near) { 8 } else { 5 };
            for v in &m.vertices[sides * 2..sides * 5] {
                let n = v.normal.map(f32::from);
                assert!(n[0] * v.position[0] + n[2] * v.position[2] > 0., "a face looks inward at {:?}", v.position);
            }
        }
    }
}
