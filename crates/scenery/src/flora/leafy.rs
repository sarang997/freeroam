//! Broadleaf trees and shrubs. A trunk carries boughs, boughs carry twigs, and at the end of each twig sits a clump of
//! leaves. Light falls on each bough's leaves as on a small crown of its own, which gives a tree its depth.
use super::shapes::{trunk, Corner, Maker, Model};
use super::sheet::Layer;
use super::space::{add, cross, dot, length, mix, sub, turn, unit, V3};

struct Crown {
    /// Pictures of leaves, taken in turn.
    leaves: &'static [Layer],
    tint: V3,
    bark: Layer,
    bark_tint: V3,
    /// Height where the crown starts, and of its middle.
    from: f32,
    heart: f32,
    /// Reach by the height in the crown from 0 to 1, as a share of the widest.
    reach: fn(f32) -> f32,
    boughs: usize,
    clumps: usize,
    /// Half the width of a clump as a share of the height.
    size: f32,
    /// How much taller than wide a clump is.
    tall: f32,
    /// How strongly clumps gather around their bough.
    pull: f32,
    stems: usize,
    trunk: f32,
    crooked: f32,
    /// Leaves hang in strands instead of turning every way.
    hangs: bool,
    /// How steeply boughs climb: 0 leaves the trunk level, 1 stands along it.
    climb: f32,
}

const BALL: fn(f32) -> f32 = |r| (1. - ((r - 0.42) / 0.62).powi(2)).max(0.).sqrt();

fn crown(model: Model, form: usize) -> Crown {
    let plain = Crown {
        leaves: &[Layer::Broad], tint: [0.98, 1., 0.92], bark: Layer::BarkDark, bark_tint: [1., 0.98, 0.95], from: 0.24, heart: 0.56, reach: BALL, boughs: 10, clumps: 172, size: 0.094, tall: 1., pull: 0.26, stems: 1, trunk: 0.026, crooked: 0.07,
        hangs: false, climb: 0.45,
    };
    let first = form == 0;
    match model {
        Model::Mango => Crown {
            leaves: &[Layer::Mango], tint: [1., 1., 0.95], from: if first { 0.17 } else { 0.22 }, heart: 0.5, reach: |r| (1. - ((r - 0.36) / 0.66).powi(2)).max(0.).powf(0.4), boughs: if first { 12 } else { 9 }, clumps: 176, size: 0.098,
            pull: 0.2, trunk: 0.036, crooked: 0.05, bark_tint: [0.9, 0.86, 0.82], ..plain
        },
        Model::Birch => Crown {
            leaves: &[Layer::Birch], tint: [1., 1., 0.92], bark: Layer::BarkBirch, bark_tint: [1., 1., 1.], from: 0.22, heart: 0.6, reach: |r| (1. - ((r - 0.45) / 0.62).powi(2)).max(0.).sqrt(), boughs: 9, clumps: 128, size: 0.075, pull: 0.3,
            stems: if first { 3 } else { 2 }, trunk: 0.017, crooked: 0.16, climb: 0.6, ..plain
        },
        Model::Eucalyptus => Crown {
            leaves: &[Layer::Eucalyptus], tint: [0.95, 1., 0.97], bark: Layer::BarkSmooth, bark_tint: [1., 0.98, 0.95], from: if first { 0.4 } else { 0.5 }, heart: 0.72, reach: |r| 0.5 + 0.5 * ((r * 1.15).min(1.) * 2.7).sin(), boughs: 9,
            clumps: 104, size: 0.062, pull: 0.34, trunk: 0.0135, crooked: 0.05, hangs: true, climb: 0.75, ..plain
        },
        Model::Poplar => Crown {
            leaves: &[Layer::Poplar], tint: [0.96, 1., 0.9], bark: Layer::BarkSmooth, bark_tint: [0.8, 0.8, 0.74], from: if first { 0.06 } else { 0.14 }, heart: 0.5, reach: |r| 0.34 + 0.66 * ((0.14 + r * 0.8) * std::f32::consts::PI).sin().powf(0.7),
            boughs: 20, clumps: 150, size: 0.04, tall: 1.6, pull: 0.12, trunk: 0.0125, crooked: 0.015, climb: 0.93, ..plain
        },
        Model::Apple => Crown {
            leaves: if form == 2 { &[Layer::Blossom] } else { &[Layer::Broad] }, tint: if form == 2 { [1., 1., 1.] } else { [1., 1., 0.84] }, bark_tint: [0.95, 0.92, 0.9], from: if first { 0.26 } else { 0.2 }, heart: 0.6, boughs: if first { 7 } else { 5 }, clumps: 104, size: 0.13, pull: 0.28, trunk: 0.034, crooked: 0.12, climb: 0.4, ..plain
        },
        Model::Rhododendron => Crown {
            leaves: &[Layer::Rhododendron], tint: [1., 1., 1.], bark_tint: [1., 0.82, 0.74], from: 0.2, heart: 0.58, boughs: 9, clumps: 116, size: 0.115, pull: 0.26, stems: if first { 3 } else { 2 }, trunk: 0.024, crooked: 0.2, climb: 0.5, ..plain
        },
        Model::Willow => Crown {
            leaves: &[Layer::Willow], tint: [1., 1., 0.96], bark_tint: [1., 0.96, 0.9], from: 0.3, heart: 0.62, reach: |r| (1. - ((r - 0.42) / 0.66).powi(2)).max(0.).sqrt(), boughs: if first { 11 } else { 8 }, clumps: 108, size: 0.135, tall: 0.99, pull: 0.2,
            stems: if first { 1 } else { 2 }, trunk: 0.036, crooked: 0.1, hangs: true, climb: 0.6, ..plain
        },
        _ => match form {
            0 => plain,
            // Wide and low, with its boughs well apart.
            1 => Crown { from: 0.2, boughs: 7, clumps: 160, pull: 0.42, tint: [1., 0.98, 0.86], crooked: 0.12, climb: 0.3, trunk: 0.03, ..plain },
            _ => Crown { from: 0.3, heart: 0.62, boughs: 12, clumps: 168, reach: |r| BALL(r) * (0.72 + 0.28 * r), tint: [0.9, 1., 0.94], pull: 0.24, climb: 0.62, ..plain },
        },
    }
}

/// A bough as a curve of three points.
struct Bough {
    root: V3,
    knee: V3,
    end: V3,
}

impl Bough {
    fn at(&self, t: f32) -> V3 {
        mix(mix(self.root, self.knee, t), mix(self.knee, self.end, t), t)
    }
}

pub fn tree(m: &mut Maker, model: Model, form: usize) {
    let w = crown(model, form);
    let aspect = model.aspect();
    let full = m.full;
    let heart: V3 = [0., w.heart, 0.];
    let sway = move |p: V3| (p[0].hypot(p[2]) / aspect).min(1.) * 0.6 * (p[1] * 1.6).min(1.);
    let place = |rise: f32, angle: f32, share: f32| -> V3 {
        let out = aspect * (w.reach)(rise) * share;
        [angle.sin() * out, w.from + (1. - w.from) * rise, angle.cos() * out]
    };

    // Stems, which part near the ground and lean away from each other.
    let mut stems = Vec::new();
    for s in 0..w.stems {
        let a = s as f32 * std::f32::consts::TAU / w.stems as f32 + m.luck(s, 50) * 1.4;
        let lean = if w.stems > 1 { aspect * 0.42 } else { aspect * 0.08 };
        let top = if w.stems > 1 { w.heart + 0.12 - s as f32 * 0.05 } else { (w.heart + 0.3).min(0.9) };
        let gap = if w.stems > 1 { w.trunk * 1.2 } else { 0. };
        let (points, radii) = trunk(m, s, [a.sin() * gap, 0., a.cos() * gap], [a.sin() * lean, top, a.cos() * lean], w.trunk * if w.stems > 1 { 0.82 } else { 1. }, 0.22, 6, w.crooked);
        let open = |p: V3| if p[1] < w.from { 0.85 - p[1] * 0.4 } else { 0.5 };
        if full || s < 2 {
            m.tube(&points, &radii, if full { 8 } else { 4 }, w.bark, w.bark_tint, 2., 0.13, |p| sway(p) * 0.4, open);
        }
        stems.push(points);
    }
    let on_stem = |s: usize, y: f32| -> V3 {
        let points = &stems[s];
        let k = points.iter().rposition(|p| p[1] <= y).unwrap_or(0).min(points.len() - 2);
        mix(points[k], points[k + 1], ((y - points[k][1]) / (points[k + 1][1] - points[k][1])).clamp(0., 1.))
    };

    let boughs: Vec<Bough> = (0..w.boughs)
        .map(|b| {
            let rise = 0.1 + ((b as f32 + 0.5) / w.boughs as f32) * 0.8;
            let end = place(rise, b as f32 * 2.399_963 + m.luck(b, 40) * 0.8, m.between(b, 41, 0.58, 0.8) * if model == Model::Willow { 0.8 } else { 1. });
            let s = b % w.stems;
            let high = stems[s][stems[s].len() - 1][1];
            let out = end[0].hypot(end[2]);
            let root = on_stem(s, (end[1] - 0.04 - out * (0.35 + w.climb * 1.9)).clamp(w.from * 0.62, high - 0.02));
            let mut knee = mix(root, end, 0.5);
            // Level boughs rise at their end, and steep ones first swing out.
            let swing = (w.climb - 0.5) * 0.3;
            knee = [knee[0] * (1. + swing) + (m.luck(b, 42) - 0.5) * 0.04, knee[1] - swing * out * 0.8 + 0.01, knee[2] * (1. + swing) + (m.luck(b, 43) - 0.5) * 0.04];
            Bough { root, knee, end }
        })
        .collect();
    for (b, bough) in boughs.iter().enumerate() {
        let r = w.trunk * m.between(b, 44, 0.34, 0.5) * (1.15 - b as f32 / w.boughs as f32 * 0.5);
        if full {
            m.tube(&[bough.at(0.), bough.at(0.34), bough.at(0.68), bough.at(1.)], &[r, r * 0.76, r * 0.5, r * 0.22], 5, w.bark, w.bark_tint, 1., 0.1, sway, |_| 0.5);
        } else if b % 2 == 0 {
            m.tube(&[bough.at(0.), bough.at(0.9)], &[r, r * 0.4], 3, w.bark, w.bark_tint, 1., 0.1, sway, |_| 0.5);
        }
    }

    let clumps = if full { w.clumps } else { (w.clumps as f32 * if w.hangs { 0.32 } else { 0.24 }) as usize };
    let size = if full { w.size } else { w.size * if w.hangs { 1.5 } else { 1.85 } };
    // Pick whole clumps from the detailed crown, including their colours
    // and branch attachments. Keep a sample from each height interval.
    for slot in 0..clumps {
        let c = ((2 * slot + 1) * w.clumps) / (2 * clumps);
        let t = (c as f32 + 0.5) / w.clumps as f32;
        let rise = (t + (m.luck(c, 0) - 0.5) * 0.1).clamp(0., 1.);
        let angle = c as f32 * 2.399_963 + (m.luck(c, 1) - 0.5) * 0.9;
        // Every sixth or so is a small spray that sticks out of the outline.
        let stray = m.luck(c, 9) < 0.2;
        let share = if stray { m.between(c, 2, 1.02, 1.16) } else { (0.3 + m.luck(c, 2) * 0.7).sqrt() };
        // Crowns bulge here and give way there.
        let lumps = 0.86 + 0.22 * (angle * 2. + rise * 5. + m.luck(0, 45) * 6.).sin() * (rise * 9. + angle + m.luck(0, 46) * 6.).cos();
        let room = (aspect * (w.reach)(rise) * lumps - w.size * 0.5).max(aspect * 0.04);
        let mut at: V3 = [angle.sin() * room * share, w.from + w.size * 0.3 + (1. - w.from - w.size * 0.95) * rise, angle.cos() * room * share];
        let far = |b: &Bough| {
            let d = sub(b.end, at);
            d[0] * d[0] + d[1] * d[1] * 1.3 + d[2] * d[2]
        };
        let near = boughs.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let mut lump = heart;
        if let Some(b) = near {
            at = mix(at, b.end, w.pull * m.between(c, 3, 0.2, 1.4) * if stray { 0.3 } else { 1. });
            lump = add(b.end, sub(b.end, heart), -0.16);
            if full && !(w.hangs && w.tall < 1.) && (stray || c % 3 == 0) {
                let from = b.at(m.between(c, 4, 0.5, 0.9));
                let r = w.trunk * 0.1;
                m.tube(&[from, mix(from, at, 0.8)], &[r, r * 0.4], 3, w.bark, w.bark_tint.map(|v| v * 0.8), 1., 0.1, sway, |_| 0.42);
            }
        }
        let s = size * m.between(c, 5, 0.8, 1.2) * if stray { 0.72 } else { 1. };
        let tone = m.between(c, 6, 0.8, 1.);
        let warm = m.between(c, 7, -0.05, 0.05);
        let clump = Clump {
            at, size: s, tall: w.tall, lump, heart, aspect, from: w.from, layer: w.leaves[c % w.leaves.len()], tint: [w.tint[0] * tone * (1. + warm), w.tint[1] * tone, w.tint[2] * tone * (1. - warm)], beat: m.luck(c, 8), sway: &sway,
        };
        if w.hangs {
            strands(m, &clump, c);
        } else {
            leaves(m, &clump, c);
        }
    }
}

struct Clump<'a> {
    at: V3,
    size: f32,
    tall: f32,
    /// The middle of the bough's own leaves, and of the whole crown.
    lump: V3,
    heart: V3,
    aspect: f32,
    from: f32,
    layer: Layer,
    tint: V3,
    beat: f32,
    sway: &'a dyn Fn(V3) -> f32,
}

impl Clump<'_> {
    fn corner(&self, p: V3, uv: [f32; 2], own: V3, edge: f32) -> Corner {
        let whole = unit([p[0] - self.heart[0], (p[1] - self.heart[1]) * 0.9 + 0.1, p[2] - self.heart[2]]);
        let bough = unit(add(sub(p, self.lump), [0., 1., 0.], 0.02));
        let normal = unit(add(add(add(whole.map(|v| v * 0.6), bough, 0.42), own, 0.5), [0., 1., 0.], 0.12));
        // Deep inside is dark, and so is the underside of every bough.
        let depth = (p[0].hypot(p[2]) / self.aspect).min(1.15);
        let rise = ((p[1] - self.from) / (1. - self.from)).clamp(0., 1.);
        let hollow = (length(sub(p, self.lump)) / (self.aspect * 0.5)).min(1.);
        let open = 0.2 + depth.max(rise * rise) * 0.46 + hollow * 0.16 + rise * 0.14 + bough[1] * 0.12;
        let out = depth.max(rise * 0.8).min(1.);
        Corner { at: p, normal, uv, tint: self.tint, open, through: 0.3 + out * 0.55, sway: (self.sway)(p), flutter: 0.35 + edge * 0.5 }
    }
}

/// A clump of leaves: one cupped card that faces out of the crown, and others across it so that no side looks thin.
fn leaves(m: &mut Maker, c: &Clump, id: usize) {
    let out = unit(add(sub(c.at, c.lump), sub(c.at, c.heart), 0.7));
    let helper = if out[1].abs() > 0.9 { [1., 0., 0.] } else { [0., 1., 0.] };
    // Down in the picture stays roughly down in the tree, because leaves hang.
    let roll = (m.luck(id, 20) - 0.5) * 1.5 / c.tall;
    let right = turn(unit(cross(helper, out)), out, roll);
    let up = cross(out, right);
    let flip = if m.luck(id, 21) < 0.5 { -1. } else { 1. };
    let s = c.size;
    if m.full {
        let first: Vec<u32> = (0..9)
            .map(|k| {
                let (a, b) = ((k % 3) as f32 - 1., 1. - (k / 3) as f32);
                let bulge = 0.34 - (a * a + b * b) * 0.24;
                let p = add(add(add(c.at, right, a * s), up, b * s * c.tall), out, bulge * s);
                let own = unit(add(add(out, right, a * 0.7), up, b * 0.7));
                m.corner(&c.corner(p, [0.5 + a * flip * 0.495, 0.5 - b * 0.495], own, a.hypot(b) / 1.42), c.layer, c.beat)
            })
            .collect();
        m.grid(first[0], 3, 3);
    } else {
        card(m, c, c.at, right.map(|v| v * s), up.map(|v| v * s * c.tall), flip, out);
    }
    let across = if m.full { 2 } else { 1 };
    for k in 0..across {
        let tilt = (m.luck(id, 22 + k) - 0.5) * 0.8;
        let along = turn(unit(add(out, up, tilt)), up, 0.5 - k as f32);
        let rise = unit(cross(along, cross(up, along)));
        let side = if k == 0 { up } else { unit(add(rise, right, 0.5)) };
        let across = unit(add(side, along, -dot(side, along)));
        card(m, c, add(c.at, out, s * 0.1), along.map(|v| v * s * 0.94), across.map(|v| v * s * 0.94 * c.tall), -flip, out);
    }
}

/// A flat card about a middle, spanned by half its width and half its height.
fn card(m: &mut Maker, c: &Clump, middle: V3, right: V3, up: V3, flip: f32, own: V3) {
    let first = [[-1f32, 1f32], [1., 1.], [-1., -1.], [1., -1.]].map(|[a, b]| {
        let p = add(add(middle, right, a), up, b);
        m.corner(&c.corner(p, [0.5 + a * flip * 0.495, 0.5 - b * 0.495], own, 1.), c.layer, c.beat)
    });
    m.grid(first[0], 2, 2);
}

/// Strands that hang from one place, as cards that cross.
fn strands(m: &mut Maker, c: &Clump, id: usize) {
    let s = c.size;
    let first_turn = m.luck(id, 20) * std::f32::consts::PI;
    for k in 0..if m.full { 3 } else { 2 } {
        let a = first_turn + k as f32 * std::f32::consts::PI / if m.full { 3. } else { 2. };
        let right: V3 = [a.cos(), 0., a.sin()];
        let away = unit([c.at[0], 0.02, c.at[2]]);
        // Strands hang a little away from the tree at their lower end.
        let mut rows = [0; 3];
        for (row, v) in rows.iter_mut().zip([0f32, 0.5, 1.]) {
            let corners = [-1f32, 1.].map(|u| {
                let mut p = add(c.at, right, u * s * (0.82 + v * 0.12));
                p[1] += s * (0.72 - v * 2.05) - u * u * s * 0.1;
                p = add(p, away, v * v * s * 0.18);
                m.corner(&c.corner(p, [0.5 + u * 0.49, 0.03 + v * 0.95], add(away, right, u * 0.5), 0.2 + v * 0.8), c.layer, c.beat)
            });
            *row = corners[0];
        }
        m.grid(rows[0], 2, 3);
    }
}

/// Shrubs are whole pictures that lean out from one root: 0 thorns, 1 leafy, 2 ferns.
pub fn shrub(m: &mut Maker, form: usize) {
    if form == 1 {
        return bush(m);
    }
    let aspect = Model::Shrub.aspect();
    let (layer, tint, fans): (Layer, V3, usize) = if form == 0 { (Layer::Thorn, [1., 0.98, 0.92], 12) } else { (Layer::Fern, [0.98, 1., 0.9], 10) };
    let fans = if m.full { fans } else { 4 };
    let turns = if m.full { 1. } else { 1.12 };
    for f in 0..fans {
        let angle = f as f32 * 2.399_963 + m.luck(f, 0) * 0.5;
        // Outer ones lean far, and those in the middle stand up.
        let share = (f as f32 + 0.5) / fans as f32;
        let lean = if form == 2 { 0.4 + share * 0.5 } else { 0.1 + share * 0.72 };
        let away: V3 = [angle.sin(), 0., angle.cos()];
        let right: V3 = [angle.cos(), 0., -angle.sin()];
        let tall = m.between(f, 1, 0.86, 1.04) * (1. - share * 0.1);
        let half = aspect * m.between(f, 2, 0.52, 0.66) * turns;
        let foot = away.map(|v| v * share * aspect * 0.2);
        let rows = if m.full { 3 } else { 2 };
        let flip = if m.luck(f, 3) < 0.5 { -1. } else { 1. };
        let tone = m.between(f, 4, 0.8, 1.);
        let first: Vec<u32> = (0..rows * 3)
            .map(|k| {
                let (u, v) = ((k % 3) as f32 - 1., (k / 3) as f32 / (rows - 1) as f32);
                let out = (lean * v + lean * v * v * 0.5) * tall * 0.78;
                let mut p = add(add(foot, right, u * half), away, out - u * u * half * 0.3);
                p[1] = -0.04 + v * tall * (1.02 - lean * lean * 0.34);
                let normal = unit(add(add([0., 0.75, 0.], away, 0.3 + share * 0.5), right, u * 0.4));
                let c = Corner {
                    at: p, normal, uv: [0.5 + u * flip * 0.495, 0.995 - v * 0.985], tint: tint.map(|c| c * tone), open: 0.32 + v * 0.55 + share * 0.2, through: 0.35 + v * 0.35, sway: v * 0.6, flutter: 0.2 + v * 0.5,
                };
                m.corner(&c, layer, m.luck(f, 5))
            })
            .collect();
        m.grid(first[0], 3, rows as u32);
    }
}

/// A round leafy bush: whole pictures inside, and clumps of leaves over them that break the outline.
fn bush(m: &mut Maker) {
    let aspect = Model::Shrub.aspect();
    let heart: V3 = [0., 0.3, 0.];
    let sway = |p: V3| p[1].max(0.) * 0.55;
    for f in 0..if m.full { 4 } else { 3 } {
        let a = f as f32 * 0.8 + m.luck(f, 0) * 0.3;
        let right: V3 = [a.cos(), 0., a.sin()];
        let first = [[-1f32, 1f32], [1., 1.], [-1., 0.], [1., 0.]].map(|[u, v]| {
            let at = add([0., v * 0.97 - 0.04, 0.], right, u * aspect * 0.96);
            let normal = unit(add([0., 0.6, 0.], right, u * 0.7));
            m.corner(&Corner { at, normal, uv: [0.5 + u * 0.495, 0.995 - v * 0.985], tint: [0.9, 0.96, 0.9], open: 0.3 + v * 0.5, through: 0.5, sway: sway(at), flutter: 0.2 + v * 0.4 }, Layer::Bush, m.luck(f, 5))
        });
        m.grid(first[0], 2, 2);
    }
    let clumps = if m.full { 30 } else { 7 };
    for slot in 0..clumps {
        let c = ((2 * slot + 1) * 30) / (2 * clumps);
        let t = (c as f32 + 0.5) / 30.;
        let angle = c as f32 * 2.399_963 + m.luck(c, 1) * 0.6;
        let base = m.between(c, 2, 0.2, 0.29);
        let size = base * if m.full { 1. } else { 1.6 };
        let round = (1. - (t * 1.06 - 0.12).max(0.).powi(2)).max(0.).sqrt();
        let out = (aspect * round - base * 0.5) * m.between(c, 3, 0.76, 1.08);
        let at = [angle.sin() * out, 0.12 + t * (0.94 - base * 0.7), angle.cos() * out];
        let tone = m.between(c, 6, 0.8, 1.);
        let clump = Clump { at, size, tall: 1., lump: [at[0] * 0.5, 0.25, at[2] * 0.5], heart, aspect, from: 0., layer: Layer::Broad, tint: [0.9 * tone, 0.98 * tone, 0.9 * tone], beat: m.luck(c, 8), sway: &sway };
        leaves(m, &clump, c);
    }
}
