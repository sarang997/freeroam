//! A small painter for leaves, needles and bark. Everything it draws is a tapered stroke or a leaf with a rib, laid over
//! what is there already. Besides colour it keeps the direction that each spot faces, how thin it is and how high it
//! lies, from which the light among the leaves is worked out at the end.
use std::cell::Cell;
use world::hash2;

/// Pixels on the side of the finished picture. Strokes are given in these.
pub const SIDE: usize = 512;
/// Pixels painted for each finished one along a side, which softens every edge.
const FINE: usize = 2;
const WIDE: usize = SIDE * FINE;

/// Numbers that seem random and are the same at every start.
pub struct Luck {
    seed: i32,
    /// How many numbers were drawn. In a cell, so that two can be drawn for one call.
    turn: Cell<i32>,
}

impl Luck {
    pub fn new(seed: i32) -> Self {
        Self { seed, turn: Cell::new(0) }
    }
    /// From 0 to 1.
    pub fn next(&self) -> f32 {
        self.turn.set(self.turn.get() + 1);
        hash2(self.turn.get(), self.seed, 9071) as f32
    }
    pub fn between(&self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    pub fn side(&self) -> f32 {
        if self.next() < 0.5 { -1. } else { 1. }
    }
}

pub type Rgb = [f32; 3];

/// sRGB hue in degrees, saturation and lightness in hundredths, as linear light.
pub fn hsl(h: f32, s: f32, l: f32) -> Rgb {
    let (s, l) = (s.clamp(0., 100.) / 100., l.clamp(0., 100.) / 100.);
    let a = s * l.min(1. - l);
    [0., 8., 4.].map(|n| {
        let k = (n + h.rem_euclid(360.) / 30.) % 12.;
        to_linear(l - a * (k - 3.).min(9. - k).clamp(-1., 1.))
    })
}

pub fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}

pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// What one painted spot looks like.
#[derive(Clone, Copy, Default)]
struct Spot {
    colour: Rgb,
    cover: f32,
    /// Lean to the right and downward in the picture.
    lean: [f32; 2],
    /// Light that passes through, from 0 for wood to 1 for a thin leaf.
    thin: f32,
    height: f32,
}

/// A leaf, a petal or a blade.
#[derive(Clone, Copy)]
pub struct Leaf {
    pub at: [f32; 2],
    /// Radians, clockwise on the picture from the right.
    pub angle: f32,
    pub long: f32,
    pub wide: f32,
    /// Where along it the leaf is widest, from 0 to 1.
    pub belly: f32,
    /// How deep its edge is notched, from 0 to 1.
    pub teeth: f32,
    pub colour: Rgb,
    pub tip: Rgb,
    /// Lightness of the rib against the leaf, 1 for none.
    pub rib: f32,
    /// How far its halves fold up, as the lean of each.
    pub fold: f32,
    /// Sideways bend over its length, as a share of it.
    pub bow: f32,
    pub thin: f32,
    pub height: f32,
}

pub struct Painter {
    spots: Vec<Spot>,
    /// Whether what leaves the picture at one side comes back at the other.
    wraps: bool,
}

/// The finished picture: colour with cover, and lean, thinness and openness, both as linear numbers from 0 to 1.
pub struct Painted {
    /// `SIDE` squared. Linear red, green, blue and cover.
    pub colour: Vec<[f32; 4]>,
    /// Lean to the right and downward from -1 to 1, thinness, and openness.
    pub shape: Vec<[f32; 4]>,
}

impl Painter {
    pub fn new(wraps: bool) -> Self {
        Self { spots: vec![Spot::default(); WIDE * WIDE], wraps }
    }

    /// Calls `look` with the middle of every painted pixel around a box, and lays what it returns over the picture.
    fn over(&mut self, low: [f32; 2], high: [f32; 2], look: impl Fn(f32, f32) -> Option<Spot>) {
        let f = FINE as f32;
        let side = WIDE as i32;
        let (x0, x1) = ((low[0] * f).floor() as i32 - 1, (high[0] * f).ceil() as i32 + 1);
        let (y0, y1) = ((low[1] * f).floor() as i32 - 1, (high[1] * f).ceil() as i32 + 1);
        let clip = |a: i32, b: i32| if self.wraps { (a, b.min(a + side - 1)) } else { (a.max(0), b.min(side - 1)) };
        let ((x0, x1), (y0, y1)) = (clip(x0, x1), clip(y0, y1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let Some(new) = look((x as f32 + 0.5) / f, (y as f32 + 0.5) / f) else { continue };
                let old = &mut self.spots[(y.rem_euclid(side) * side + x.rem_euclid(side)) as usize];
                let a = new.cover;
                let cover = a + old.cover * (1. - a);
                // Colours are kept as they are, not multiplied by their cover.
                let t = if cover > 0. { a / cover } else { 0. };
                *old = Spot {
                    colour: blend(old.colour, new.colour, t),
                    cover,
                    lean: [old.lean[0] + (new.lean[0] - old.lean[0]) * t, old.lean[1] + (new.lean[1] - old.lean[1]) * t],
                    thin: old.thin + (new.thin - old.thin) * t,
                    height: old.height + (new.height - old.height) * a,
                };
            }
        }
    }

    /// A round stroke that narrows from one width to another: a needle, a twig or a stem.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(&mut self, from: [f32; 2], to: [f32; 2], widths: [f32; 2], colour: Rgb, end: Rgb, thin: f32, height: f32) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let long = (dx * dx + dy * dy).sqrt().max(1e-3);
        let (ux, uy) = (dx / long, dy / long);
        let most = widths[0].max(widths[1]) / 2. + 1.;
        let low = [from[0].min(to[0]) - most, from[1].min(to[1]) - most];
        let high = [from[0].max(to[0]) + most, from[1].max(to[1]) + most];
        self.over(low, high, |x, y| {
            let (px, py) = (x - from[0], y - from[1]);
            let along = (px * ux + py * uy).clamp(0., long);
            let across = px * -uy + py * ux;
            let beyond = (px * ux + py * uy - along).abs();
            let t = along / long;
            let half = (widths[0] + (widths[1] - widths[0]) * t) / 2.;
            let off = (across * across + beyond * beyond).sqrt();
            let cover = ((half - off) * FINE as f32 + 0.5).clamp(0., 1.) * (half * FINE as f32 * 2.).min(1.);
            (cover > 0.).then(|| {
                let round = (across / half.max(0.3)).clamp(-1., 1.) * 0.8;
                Spot { colour: blend(colour, end, t), cover, lean: [-uy * round, ux * round], thin, height }
            })
        });
    }

    pub fn leaf(&mut self, l: &Leaf) {
        let (sin, cos) = l.angle.sin_cos();
        let end = [l.at[0] + cos * l.long, l.at[1] + sin * l.long];
        let room = l.wide / 2. + l.bow.abs() * l.long + 1.;
        let low = [l.at[0].min(end[0]) - room, l.at[1].min(end[1]) - room];
        let high = [l.at[0].max(end[0]) + room, l.at[1].max(end[1]) + room];
        // The outline is sin(pi t^p), whose widest place is where t^p is a half.
        let power = 0.5f32.ln() / l.belly.clamp(0.08, 0.92).ln();
        self.over(low, high, |x, y| {
            let (px, py) = (x - l.at[0], y - l.at[1]);
            let t = (px * cos + py * sin) / l.long;
            if !(0. ..=1.).contains(&t) {
                return None;
            }
            let across = py * cos - px * sin - l.bow * l.long * 4. * t * (1. - t);
            let mut half = l.wide / 2. * (t.powf(power) * std::f32::consts::PI).sin().max(0.).powf(0.85);
            if l.teeth > 0. {
                let saw = (t * l.long / 5.5).fract();
                half *= 1. - l.teeth * saw * 0.5;
            }
            let cover = ((half - across.abs()) * FINE as f32 + 0.5).clamp(0., 1.);
            (cover > 0.).then(|| {
                let v = across / half.max(0.3);
                let rib = 1. - step(0.55, 1.5, across.abs() * FINE as f32 / (1. + l.wide * 0.05));
                // Side veins run forward from the rib.
                let vein = ((t * 9. - v.abs() * 1.6) * std::f32::consts::TAU).cos().max(0.).powi(4) * step(9., 16., l.wide) * 0.5;
                let mut colour = blend(l.colour, l.tip, t);
                let light = 1. + (l.rib - 1.) * (rib + vein * 0.35 * (1. - rib)) - v.abs().powi(3) * 0.1;
                colour = colour.map(|c| c * light);
                let tilt = v.signum() * l.fold * (1. - rib) + v * 0.25;
                let nod = (t - 0.45) * 0.7;
                Spot { colour, cover, lean: [-sin * tilt + cos * nod, cos * tilt + sin * nod], thin: l.thin * (1. - rib * 0.6), height: l.height + (1. - v.abs()) * 0.02 }
            })
        });
    }

    /// Fills everything with a pattern: bark. `look` gets places from 0 to 1 and gives colour and height.
    pub fn fill(&mut self, look: impl Fn(f32, f32) -> (Rgb, f32)) {
        for (i, spot) in self.spots.iter_mut().enumerate() {
            let (x, y) = ((i % WIDE) as f32 + 0.5, (i / WIDE) as f32 + 0.5);
            let (colour, height) = look(x / WIDE as f32, y / WIDE as f32);
            *spot = Spot { colour, cover: 1., lean: [0.; 2], thin: 0., height };
        }
    }

    /// Turns differences in height into lean. For patterns whose strokes do not bring their own.
    pub fn emboss(&mut self, strength: f32) {
        let height: Vec<f32> = self.spots.iter().map(|s| s.height).collect();
        let at = |x: usize, y: usize| height[(y % WIDE) * WIDE + x % WIDE];
        for y in 0..WIDE {
            for x in 0..WIDE {
                let (dx, dy) = (at(x + WIDE - 2, y) - at(x + 2, y), at(x, y + WIDE - 2) - at(x, y + 2));
                let lean = &mut self.spots[y * WIDE + x].lean;
                *lean = [(lean[0] + dx * strength).clamp(-0.95, 0.95), (lean[1] + dy * strength).clamp(-0.95, 0.95)];
            }
        }
    }

    /// Averages the picture down and works out how much light reaches each spot past its neighbours. `depth` is how
    /// strongly a difference in height darkens.
    pub fn finish(self, depth: f32) -> Painted {
        let n = (FINE * FINE) as f32;
        let mut colour = vec![[0f32; 4]; SIDE * SIDE];
        let mut shape = vec![[0f32; 4]; SIDE * SIDE];
        let mut height = vec![0f32; SIDE * SIDE];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let o = y * SIDE + x;
                let mut sum = 0.;
                for k in 0..FINE * FINE {
                    let s = &self.spots[(y * FINE + k / FINE) * WIDE + x * FINE + k % FINE];
                    let a = s.cover;
                    sum += a;
                    height[o] += s.height * a / n;
                    for c in 0..3 {
                        colour[o][c] += s.colour[c] * a;
                    }
                    shape[o][0] += s.lean[0] * a;
                    shape[o][1] += s.lean[1] * a;
                    shape[o][2] += s.thin * a;
                }
                if sum > 0. {
                    colour[o] = colour[o].map(|v| v / sum);
                    shape[o] = shape[o].map(|v| v / sum);
                }
                colour[o][3] = sum / n;
            }
        }
        let around = soften(&soften(&height, 5, self.wraps), 9, self.wraps);
        for (s, (h, a)) in shape.iter_mut().zip(height.iter().zip(&around)) {
            s[3] = (1. - (a - h).max(0.) * depth).clamp(0.25, 1.);
        }
        Painted { colour, shape }
    }
}

/// Average over a square of `2 r + 1` pixels a side.
fn soften(v: &[f32], r: usize, wraps: bool) -> Vec<f32> {
    let pass = |v: &[f32], step: usize, next: usize| {
        let mut out = vec![0.; v.len()];
        for line in 0..SIDE {
            let at = |i: isize| {
                let i = if wraps { i.rem_euclid(SIDE as isize) } else { i.clamp(0, SIDE as isize - 1) };
                v[line * next + i as usize * step]
            };
            let r = r as isize;
            let mut sum: f32 = (-r..=r).map(at).sum();
            for i in 0..SIDE as isize {
                out[line * next + i as usize * step] = sum / (2 * r + 1) as f32;
                sum += at(i + r + 1) - at(i - r);
            }
        }
        out
    };
    pass(&pass(v, 1, SIDE), SIDE, 1)
}
