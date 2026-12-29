//! Deodars, firs and chir pines, built branch by branch. A branch of the first two is a flat plate seen from above with a
//! curtain of twigs under it, which is what one sees from the side. That gives them their tiers and their droop.
use super::shapes::{trunk, Corner, Maker, Model};
use super::sheet::{Layer, SPINE};
use super::space::{add, cross, mix, unit, V3};

/// How the branches of a conifer are set.
struct Whorls {
    model: Model,
    top: Layer,
    side: Layer,
    tint: V3,
    /// Height of the lowest branches.
    from: f32,
    tiers: usize,
    branches: usize,
    /// How evenly branches of one tier share a height. 0 puts all of them at one.
    scatter: f32,
    /// Length of a branch by its height in the crown, from 0 to 1.
    reach: fn(f32) -> f32,
    uneven: f32,
    /// Share of branches that are missing.
    gaps: f32,
    /// Slope at which branches leave the trunk, and how far they have fallen at the tip, as shares of their length.
    lift: f32,
    droop: f32,
    /// Width of the plate and height of the curtain, as shares of the length.
    wide: f32,
    hang: f32,
    thick: f32,
    /// Sections along each branch.
    along: usize,
    /// Whether branches have wood of their own.
    wood: bool,
    lean: f32,
}

/// Rows of the pictures that have something in them.
const PLATE: [f32; 2] = [0.14, 0.86];
const CURTAIN: [f32; 2] = [0.11, 0.66];

pub fn cedar(m: &mut Maker, form: usize) {
    let w = Whorls {
        model: Model::Cedar, top: Layer::CedarTop, side: Layer::CedarSide, tint: [0.96, 1., 0.97], from: 0.08, tiers: 21, branches: 7, scatter: 0.6, reach: |r| (1. - r).powf(0.8) * (0.72 + 0.28 * (r * 7.).min(1.)) + 0.05,
        uneven: 0.42, gaps: 0.05, lift: 0.1, droop: 0.4, wide: 0.94, hang: 0.8, thick: 0.017, along: 2, wood: true, lean: 0.012,
    };
    match form {
        0 => whorled(m, &w),
        // A tall one from a dense stand: narrower, with a bare foot and gaps.
        1 => whorled(m, &Whorls { from: 0.2, tiers: 19, branches: 6, reach: |r| ((1. - r).powf(0.62) * 0.74 + 0.05) * (0.7 + 0.3 * (r * 5.).min(1.)), uneven: 0.55, gaps: 0.12, droop: 0.46, tint: [0.9, 0.97, 0.98], ..w }),
        // An old one with wide level arms and a flat top.
        _ => whorled(m, &Whorls {
            from: 0.13, tiers: 16, branches: 8, scatter: 0.3, reach: |r| (1.12 - r * 0.62) * (1. - (r.max(0.72) - 0.72) * 2.1) * (0.75 + 0.25 * (r * 6.).min(1.)), uneven: 0.5, gaps: 0.12, lift: 0.17, droop: 0.34, thick: 0.024,
            tint: [1., 1., 0.93], ..w
        }),
    }
}

pub fn fir(m: &mut Maker, form: usize) {
    let w = Whorls {
        model: Model::Fir, top: Layer::FirTop, side: Layer::FirSide, tint: [1., 1., 1.], from: 0.04, tiers: 25, branches: 7, scatter: 0.9, reach: |r| (1. - r).powf(0.72) * 0.97 + 0.04, uneven: 0.3, gaps: 0.03, lift: -0.06,
        droop: 0.55, wide: 1.05, hang: 0.95, thick: 0.0145, along: 2, wood: false, lean: 0.006,
    };
    match form {
        0 => whorled(m, &w),
        1 => whorled(m, &Whorls { from: 0.14, tiers: 23, reach: |r| (1. - r).powf(0.5) * 0.74 + 0.04, uneven: 0.42, gaps: 0.12, tint: [0.92, 0.98, 1.], ..w }),
        _ => whorled(m, &Whorls { from: 0.03, tiers: 24, branches: 7, reach: |r| (1. - r).powf(0.95) * 1.08 + 0.05, uneven: 0.36, gaps: 0.06, droop: 0.62, tint: [1., 1., 0.9], ..w }),
    }
}

fn whorled(m: &mut Maker, w: &Whorls) {
    let aspect = w.model.aspect();
    let full = m.full;
    let (tiers, branches) = (w.tiers, w.branches);
    // Fewer branches are wider and hang lower, so that both levels close the same outline.
    let (wide, hang) = if full { (w.wide, w.hang) } else { (w.wide * 1.45, w.hang * 1.5) };
    let head = [w.lean * 2., 0.955, w.lean];
    let steps = if full { 7 } else { 2 };
    let (points, radii) = trunk(m, 0, [0.; 3], head, w.thick, 0.12, steps, w.lean * 1.6);
    let sway = |p: V3| p[0].hypot(p[2]) / aspect * 0.15;
    m.tube(&points, &radii, if full { 9 } else { 4 }, Layer::BarkDark, [0.92, 0.9, 0.9], 2., 0.075, sway, |p| if p[1] < w.from { 0.75 } else if full { 0.3 } else { 0.18 });

    for tier in 0..tiers {
        let t = (tier as f32 + 0.5) / tiers as f32;
        for b in 0..branches {
            // Keep two of each five limbs, shifting the pattern up the tree.
            // Original tier and branch IDs keep the angles and gaps fixed.
            if !full && (tier * 3 + b * 2) % 5 >= 2 { continue; }
            let id = tier * 16 + b;
            if m.luck(id, 9) < w.gaps {
                continue;
            }
            let rise = (t + (m.luck(id, 0) - 0.5) * w.scatter / tiers as f32 * 1.6).clamp(0., 1.);
            // Tiers stand closer toward the top, where branches are short.
            let y = w.from + (0.965 - w.from) * (1. - (1. - rise).powf(1.32));
            let angle = (b as f32 + (tier % 2) as f32 * 0.5 + (m.luck(id, 1) - 0.5) * 0.7) / branches as f32 * std::f32::consts::TAU + tier as f32 * 0.37;
            // Every other branch is short, so that a tier is no disc.
            let short = if b % 2 == tier % 2 { 1. } else { 0.84 };
            let long = ((w.reach)(rise) * aspect * (1. - w.uneven * 0.6 + m.luck(id, 2) * w.uneven) * short).max(0.018);
            let droop = w.droop * (1. - rise * 0.75) * m.between(id, 3, 0.7, 1.35);
            let lift = w.lift + rise * 0.3;
            let (sin, cos) = angle.sin_cos();
            let (out, side): (V3, V3) = ([sin, 0., cos], [cos, 0., -sin]);
            let foot = mix(add([0.; 3], head, y), [0., y, 0.], 0.3);
            let curve = |u: f32| -> V3 {
                let mut p = add(foot, out, u * long);
                p[1] += (lift * u - droop * u.powf(2.1)) * long;
                p
            };
            let tone = m.between(id, 4, 0.82, 1.08);
            let tint = w.tint.map(|c| c * tone.min(1.));
            let shape = Branch { curve: &curve, out, side, long, rise, tint, beat: m.luck(id, 5) };
            if full && w.wood && rise < 0.4 {
                let points = [curve(-0.02), curve(0.4), curve(0.8)];
                let r = w.thick * (0.36 - rise * 0.3) * (long / aspect).clamp(0.4, 1.);
                m.tube(&points, &[r, r * 0.6, r * 0.2], 3, Layer::BarkDark, [0.85, 0.8, 0.78], 1., 0.05, |p| (p[0].hypot(p[2]) / aspect).min(1.) * 0.5, |_| 0.35);
            }
            plate(m, &shape, w.top, long * wide + aspect * 0.05, if full { w.along } else { 1 });
            curtain(m, &shape, w.side, long * hang + aspect * if full { 0.06 } else { 0.1 }, if full { 2 } else { 1 });
            if full || b % 2 == 0 {
                for share in if full && long > aspect * 0.55 { &[0.4, 0.76][..] } else { &[0.6][..] } {
                    skirt(m, &shape, w.side, *share, wide, long * hang * 0.72 + aspect * 0.05);
                }
            }
        }
    }
    // The leading shoot, whose tip nods.
    for k in 0..if full { 3 } else { 2 } {
        let (sin, cos) = (k as f32 * 1.05 + 0.3).sin_cos();
        let first: Vec<u32> = (0..6)
            .map(|i| {
                let (u, s) = ((i / 2) as f32 / 2., (i % 2) as f32 * 2. - 1.);
                let half = aspect * 0.24 * (1. - u * 0.35);
                let at = add(add([head[0], 0.872 + u * 0.128, head[2]], [sin, 0., cos], s * half), [1., -0.25, 0.4], u * u * 0.014);
                let normal = unit([sin * s * 0.6 + 0.2, 0.75, cos * s * 0.6]);
                Corner { at, normal, uv: [0.06 + u * 0.93, 0.5 + s * 0.36], tint: w.tint, open: 0.9 + u * 0.1, through: 0.7, sway: 0.25 + u * 0.4, flutter: 0.4 }
            })
            .map(|c| m.corner(&c, w.top, 0.5))
            .collect();
        m.grid(first[0], 2, 3);
    }
}

/// What the parts of one branch share.
struct Branch<'a> {
    curve: &'a dyn Fn(f32) -> V3,
    out: V3,
    side: V3,
    long: f32,
    rise: f32,
    tint: V3,
    beat: f32,
}

impl Branch<'_> {
    /// How open a place `u` along the branch is, and lower or higher than it by `down` shares of its hanging twigs.
    fn open(&self, u: f32, down: f32) -> f32 {
        (0.2 + u.powf(0.8) * 0.62 + self.rise * 0.28).min(1.) * (1. - down * 0.3)
    }
    /// Light on a crown comes as if from its surface, here tipped up as plates are.
    fn normal(&self, u: f32, across: f32, up: f32) -> V3 {
        let away = 0.32 + u * 0.55;
        unit(add(add([0., up, 0.], self.out, away), self.side, across))
    }
}

/// The flat top of a branch, folded a little along its middle.
fn plate(m: &mut Maker, b: &Branch, layer: Layer, wide: f32, along: usize) {
    let sides: &[f32] = if m.full { &[-1., 0., 1.] } else { &[-1., 1.] };
    let first = (0..=along)
        .map(|i| {
            let u = i as f32 / along as f32;
            let at = (b.curve)(u);
            sides.iter().map(|&s| {
                let half = wide * 0.5 * (PLATE[1] - PLATE[0]);
                let mut p = add(at, b.side, s * half);
                p[1] -= s.abs() * half * (0.2 + u * 0.24);
                let c = Corner {
                    at: p, normal: b.normal(u, s * 0.42, 0.72), uv: [0.01 + u * 0.985, 0.5 + s * 0.5 * (PLATE[1] - PLATE[0])], tint: b.tint, open: b.open(u, s.abs() * 0.2), through: 0.35 + u * 0.4, sway: 0.1 + u * 0.75,
                    flutter: 0.15 + (u * 0.6 + s.abs() * 0.4) * 0.6,
                };
                m.corner(&c, layer, b.beat)
            }).collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    m.grid(first[0][0], sides.len() as u32, along as u32 + 1);
}

/// What hangs along a branch, seen from its side.
/// `tall` is how far the whole picture reaches down.
fn curtain(m: &mut Maker, b: &Branch, layer: Layer, tall: f32, along: usize) {
    let first = (0..=along)
        .map(|i| {
            let u = i as f32 / along as f32;
            let at = (b.curve)(u);
            CURTAIN.map(|v| {
                let mut p = add(at, b.side, (v - SPINE) * b.long * 0.12);
                p[1] -= (v - SPINE) * tall;
                let down = ((v - SPINE) / (CURTAIN[1] - SPINE)).max(0.);
                let c = Corner {
                    at: p, normal: b.normal(u, 0.1, 0.42 - down * 0.25), uv: [0.01 + u * 0.985, v], tint: b.tint, open: b.open(u, down), through: 0.3 + u * 0.4, sway: 0.1 + u * 0.75, flutter: 0.15 + (u * 0.4 + down * 0.6) * 0.7,
                };
                m.corner(&c, layer, b.beat)
            })
        })
        .collect::<Vec<_>>();
    m.grid(first[0][0], 2, along as u32 + 1);
}

/// What hangs from the side twigs of a branch, for those who look along it.
fn skirt(m: &mut Maker, b: &Branch, layer: Layer, share: f32, wide: f32, tall: f32) {
    let middle = (b.curve)(share);
    let half = b.long * wide * (0.42 - (share - 0.45).abs() * 0.3);
    for s in [-1f32, 1.] {
        let first = [0f32, 1.]
            .map(|e| {
                let mut at = add(middle, b.side, s * e * half);
                at[1] -= e * half * 0.42;
                CURTAIN.map(|v| {
                    let mut p = add(at, b.out, (v - SPINE) * b.long * 0.1);
                    p[1] -= (v - SPINE) * tall;
                    let down = ((v - SPINE) / (CURTAIN[1] - SPINE)).max(0.);
                    let c = Corner {
                        at: p, normal: b.normal(share, s * e * 0.7, 0.4 - down * 0.2), uv: [0.36 + e * 0.63, v], tint: b.tint, open: b.open(share * 0.6 + e * 0.35, down), through: 0.3 + e * 0.35, sway: 0.1 + share * 0.75,
                        flutter: 0.2 + (e * 0.4 + down * 0.6) * 0.7,
                    };
                    m.corner(&c, layer, b.beat)
                })
            });
        m.grid(first[0][0], 2, 2);
    }
}

/// Chir pine: a long bare trunk in red plates under a loose crown, whose limbs turn up and end in tufts of long needles.
pub fn pine(m: &mut Maker, form: usize) {
    let aspect = Model::Pine.aspect();
    let full = m.full;
    let (from, limbs, lean, round): (f32, usize, f32, f32) = [(0.36, 40, 0.02, 2.4), (0.52, 32, 0.045, 1.9), (0.26, 44, 0.015, 3.2)][form];
    let head = [lean, 0.93, lean * 0.6];
    let (points, radii) = trunk(m, 0, [0.; 3], head, 0.0165, 0.2, 9, 0.02 + lean * 0.5);
    let on_trunk = |y: f32| -> V3 {
        let k = points.iter().rposition(|p| p[1] <= y).unwrap_or(0).min(points.len() - 2);
        mix(points[k], points[k + 1], ((y - points[k][1]) / (points[k + 1][1] - points[k][1])).clamp(0., 1.))
    };
    m.tube(&points, &radii, if full { 10 } else { 5 }, Layer::BarkPine, [1., 0.96, 0.92], 2., 0.09, |p| p[0].hypot(p[2]) / aspect * 0.1, |p| if p[1] < from { 0.9 } else { 0.62 });
    // Keep every limb at its original height and angle. Thin the shoots
    // on that limb rather than growing a second, unrelated crown.
    let grown = if full { 1. } else { 1.42 };
    for l in 0..limbs {
        let t = (l as f32 + 0.5) / limbs as f32;
        let y = from + (0.93 - from) * t;
        let angle = l as f32 * 2.399_963 + (m.luck(l, 0) - 0.5) * 0.7;
        let out: V3 = [angle.sin(), 0., angle.cos()];
        let reach = (0.55 + t * 1.5).min(1.) * (1. - (((t - 0.1).max(0.)) / 0.95).powf(round)).max(0.05).sqrt();
        let long = aspect * reach * m.between(l, 1, 0.62, 1.);
        let bow = m.between(l, 2, 0.32, 0.62) + t * 0.25;
        let sink = m.between(l, 3, 0.02, 0.2) * (1. - t);
        let foot = on_trunk(y);
        let curve = |u: f32| -> V3 {
            let mut p = add(foot, out, long * (u - u * u * 0.12));
            p[1] += long * (bow * u * u - sink * u);
            p
        };
        let sway = move |p: V3| (p[0].hypot(p[2]) / aspect).min(1.) * 0.55;
        if full {
            let r = 0.0056 * (long / aspect).powf(0.6) * (1.15 - t * 0.6);
            m.tube(&[curve(0.), curve(0.5), curve(0.95)], &[r, r * 0.66, r * 0.34], 4, Layer::BarkPine, [0.86, 0.74, 0.68], 1., 0.05, sway, |_| 0.55);
        }
        let shoots: &[(f32, f32)] = &[(0.36, -0.8), (0.52, 0.95), (0.66, -0.9), (0.78, 0.75), (0.88, -0.6), (1., 0.)];
        for (k, (share, aside)) in shoots.iter().enumerate() {
            if !full && k != 1 + l % 2 && k != 4 + l % 2 { continue; }
            let id = l * 8 + k;
            let root = curve(*share * 0.94);
            let aside = aside * m.between(id, 10, 0.7, 1.3);
            let ahead = unit(add(add(out, cross([0., 1., 0.], out), aside), [0., 1., 0.], m.between(id, 11, 0.25, 0.75) + t * 0.35));
            let size = m.between(id, 12, 0.078, 0.1) * grown * (1. - t * 0.18);
            // The outer half of a branch is where the needles are, so the root of a tuft sits back on it.
            let middle = add(root, ahead, size * 0.42);
            let heart = [foot[0], y.max(0.45) - 0.03, foot[2]];
            let open = (0.42 + share * 0.3 + t * 0.35).min(1.);
            let roll = m.luck(id, 13) * 3.;
            let planes = if full { 3 } else { 2 };
            for plane in 0..planes {
                let (sin, cos) = (roll + plane as f32 / 3. * std::f32::consts::PI).sin_cos();
                let flat = unit(cross(ahead, [0., 1., 0.]));
                let across = add(flat.map(|v| v * cos), cross(flat, ahead), sin);
                let first = [-1f32, 1.].map(|u| {
                    [-1f32, 1.].map(|v| {
                        let at = add(add(middle, ahead, u * size * 0.5), across, v * size * 0.5);
                        let round = unit(super::space::sub(at, add(root, ahead, size * 0.1)));
                        let normal = unit(add(add([0., 0.35, 0.], unit(super::space::sub(at, heart)), 0.6), round, 0.55));
                        let c = Corner {
                            at, normal, uv: [0.5 + u * 0.49, 0.5 + v * 0.49], tint: [1., 1., 0.96].map(|c: f32| c * m.between(id, 14, 0.84, 1.)), open: open * (0.86 + u * 0.14), through: 0.45 + u * 0.2, sway: sway(at), flutter: 0.35 + u * 0.3,
                        };
                        m.corner(&c, Layer::Pine, m.luck(l, 5))
                    })
                });
                m.grid(first[0][0], 2, 2);
            }
        }
    }
}
