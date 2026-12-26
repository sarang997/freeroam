//! Paints everything leafy, as `sheet.ts` does, but larger and with more to it: each picture is a layer of its own, so
//! that bark can repeat, and beside its colour it has a shape. All of it is drawn at start-up, in parallel.
use super::paint::{blend, hsl, step, to_srgb, Leaf, Luck, Painted, Painter, Rgb, SIDE};
use rayon::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;
use world::hash2;

/// A picture on the sheet. Its number is the layer of the texture, and stands in the lowest byte of a vertex's material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Layer {
    /// Bark repeats both ways: U runs around the trunk and V up it.
    BarkPine,
    BarkDark,
    BarkBirch,
    BarkSmooth,
    /// Tufts of long needles at the end of a twig that comes in from the left.
    Pine,
    /// Branches seen from above. They run from the trunk at U = 0 to their tip at U = 1.
    CedarTop,
    /// Branches seen from the side, with what hangs from them.
    CedarSide,
    FirTop,
    FirSide,
    /// Round sprays of leaves about the middle of the picture.
    Broad,
    Mango,
    Birch,
    Poplar,
    /// Twigs that hang from the top of the picture.
    Eucalyptus,
    Willow,
    Blossom,
    Rhododendron,
    /// Whole small plants that stand on the lower edge of the picture.
    Thorn,
    Bush,
    Fern,
    Grass,
    Weeds,
    Wheat,
    Mustard,
    Cane,
    Flowers,
}

pub const LAYERS: usize = 26;

impl Layer {
    pub const ALL: [Layer; LAYERS] = [
        Layer::BarkPine, Layer::BarkDark, Layer::BarkBirch, Layer::BarkSmooth, Layer::Pine, Layer::CedarTop, Layer::CedarSide, Layer::FirTop, Layer::FirSide, Layer::Broad, Layer::Mango, Layer::Birch,
        Layer::Poplar, Layer::Eucalyptus, Layer::Willow, Layer::Blossom, Layer::Rhododendron, Layer::Thorn, Layer::Bush, Layer::Fern, Layer::Grass, Layer::Weeds, Layer::Wheat, Layer::Mustard,
        Layer::Cane, Layer::Flowers,
    ];
    /// Whether the picture repeats and has no holes.
    pub fn is_bark(self) -> bool {
        (self as u8) < 4
    }
    /// How rough the surface is. Leathery leaves shine a little.
    pub fn roughness(self) -> f32 {
        match self {
            Layer::Mango | Layer::Rhododendron => 0.55,
            Layer::Broad | Layer::Eucalyptus | Layer::Poplar | Layer::Cane => 0.62,
            Layer::BarkBirch | Layer::BarkSmooth => 0.72,
            Layer::BarkPine | Layer::BarkDark => 0.92,
            _ => 0.7,
        }
    }
}

impl Layer {
    /// How much light the layer throws back on average, by measurements of real leaves and bark. Pictures with flowers
    /// keep what was painted.
    fn mean(self) -> Option<[f32; 3]> {
        Some(match self {
            Layer::BarkPine => [0.2, 0.108, 0.066],
            Layer::BarkDark => [0.112, 0.088, 0.068],
            Layer::BarkBirch => [0.52, 0.47, 0.42],
            Layer::BarkSmooth => [0.38, 0.34, 0.28],
            Layer::Pine => [0.088, 0.122, 0.042],
            Layer::CedarTop | Layer::CedarSide => [0.062, 0.093, 0.06],
            Layer::FirTop | Layer::FirSide => [0.032, 0.057, 0.032],
            Layer::Broad => [0.075, 0.115, 0.032],
            Layer::Mango => [0.042, 0.076, 0.024],
            Layer::Birch => [0.125, 0.165, 0.045],
            Layer::Poplar => [0.112, 0.16, 0.044],
            Layer::Eucalyptus => [0.09, 0.125, 0.074],
            Layer::Willow => [0.13, 0.17, 0.056],
            Layer::Thorn => [0.125, 0.122, 0.07],
            Layer::Bush => [0.062, 0.1, 0.03],
            Layer::Fern => [0.088, 0.15, 0.034],
            Layer::Grass => [0.105, 0.14, 0.04],
            _ => return None,
        })
    }
}

/// Layers of a picture with their own smaller copies, which keep the same share of every layer solid. Distant trees
/// would go bald with the usual ones.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// Size of the largest copy.
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub srgb: bool,
    /// The largest copy first, each with all layers one after another, four bytes a texel.
    pub levels: Vec<Vec<u8>>,
}

/// Everything painted for plants.
#[derive(Clone, Debug)]
pub struct Sheets {
    /// Colour in sRGB and cover. A half is where the edge of a leaf runs.
    pub colour: Sheet,
    /// Lean to the right and downward (128 is upright), how much light passes through, and how open it is to the light
    /// among its neighbours. Half as wide as the colours.
    pub shape: Sheet,
}

/// Colour and shape of one layer in all their sizes.
type Copies = (Vec<Vec<u8>>, Vec<Vec<u8>>);

/// Paints all layers.
pub fn paint_sheets() -> Sheets {
    let made: Vec<Copies> = Layer::ALL.into_par_iter().map(|layer| copies(paint(layer), SIDE, SIDE.ilog2() as usize + 1, !layer.is_bark())).collect();
    gather(&made, SIDE as u32, SIDE as u32)
}

/// Puts layers of one size on two sheets.
pub(super) fn gather(made: &[Copies], width: u32, height: u32) -> Sheets {
    let all = |pick: fn(&Copies) -> &Vec<Vec<u8>>| -> Vec<Vec<u8>> {
        (0..pick(&made[0]).len()).into_par_iter().map(|level| made.iter().flat_map(|m| pick(m)[level].iter().copied()).collect()).collect()
    };
    Sheets {
        colour: Sheet { width, height, layers: made.len() as u32, srgb: true, levels: all(|m| &m.0) },
        shape: Sheet { width: width / 2, height: height / 2, layers: made.len() as u32, srgb: false, levels: all(|m| &m.1) },
    }
}

/// Smaller and smaller copies of one layer, `count` in all, for its colour and for its shape. With `hold` every copy keeps
/// the share that is solid in the first.
pub(super) fn copies(painted: Painted, width: usize, count: usize, hold: bool) -> Copies {
    let Painted { mut colour, mut shape } = painted;
    let mut width = width;
    bleed(&mut colour, &mut shape, width, count);
    let solid = |colour: &[[f32; 4]], scale: f32| colour.iter().filter(|c| c[3] * scale > 0.5).count() as f32 / colour.len() as f32;
    let target = solid(&colour, 1.);
    let mut out = (Vec::new(), Vec::new());
    for level in 0..count {
        let mut scale = 1.;
        if level > 0 && hold {
            let (mut low, mut high) = (0.4, 8.);
            for _ in 0..12 {
                scale = (low + high) / 2.;
                if solid(&colour, scale) < target {
                    low = scale;
                } else {
                    high = scale;
                }
            }
            scale = high;
        }
        let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        out.0.push(colour.iter().flat_map(|c| [srgb_byte(c[0]), srgb_byte(c[1]), srgb_byte(c[2]), byte(c[3] * scale)]).collect());
        if level > 0 {
            out.1.push(shape.iter().flat_map(|s| [byte(s[0] * 0.5 + 0.502), byte(s[1] * 0.5 + 0.502), byte(s[2]), byte(s[3])]).collect());
        }
        if level + 1 < count {
            (colour, shape) = halve(&colour, &shape, width);
            width /= 2;
        }
    }
    out
}

/// `to_srgb` in a byte, from a table, because it is asked for millions of times.
fn srgb_byte(v: f32) -> u8 {
    static TABLE: LazyLock<Vec<u8>> = LazyLock::new(|| (0..=8191).map(|i| (to_srgb((i as f32 / 8191.).powi(2)) * 255.).round() as u8).collect());
    TABLE[(v.clamp(0., 1.).sqrt() * 8191.) as usize]
}

/// Half as wide. Clear spots do not count, so that edges do not turn dark.
fn halve(colour: &[[f32; 4]], shape: &[[f32; 4]], width: usize) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let (half, count) = (width / 2, colour.len() / 4);
    let (mut small, mut lean) = (Vec::with_capacity(count), Vec::with_capacity(count));
    for i in 0..count {
        let (x, y) = (i % half * 2, i / half * 2);
        let at = [y * width + x, y * width + x + 1, (y + 1) * width + x, (y + 1) * width + x + 1];
        let weights = at.map(|o| colour[o][3] + 1e-4);
        let share = 1. / weights.iter().sum::<f32>();
        let weigh = |v: &[[f32; 4]]| -> [f32; 4] { std::array::from_fn(|k| (v[at[0]][k] * weights[0] + v[at[1]][k] * weights[1] + v[at[2]][k] * weights[2] + v[at[3]][k] * weights[3]) * share) };
        let mut c = weigh(colour);
        c[3] = at.iter().map(|&o| colour[o][3]).sum::<f32>() / 4.;
        small.push(c);
        lean.push(weigh(shape));
    }
    (small, lean)
}

/// Gives clear spots the colour of the leaves around them, which is what a filter mixes in at an edge.
fn bleed(colour: &mut [[f32; 4]], shape: &mut [[f32; 4]], width: usize, count: usize) {
    let mut levels = vec![halve(colour, shape, width)];
    for l in 1..count - 1 {
        let (c, s) = &levels[l - 1];
        levels.push(halve(c, s, width >> l));
    }
    for (o, (c, s)) in colour.iter_mut().zip(shape.iter_mut()).enumerate() {
        if c[3] > 0.02 {
            continue;
        }
        let (x, y) = (o % width, o / width);
        // The smallest copy that has something in it here.
        let found = levels.iter().enumerate().find_map(|(l, (lc, ls))| {
            let at = (y >> (l + 1)) * (width >> (l + 1)) + (x >> (l + 1));
            (lc[at][3] > 0.02).then(|| (lc[at], ls[at]))
        });
        if let Some((near, lean)) = found {
            *c = [near[0], near[1], near[2], c[3]];
            *s = lean;
        }
    }
}

/// One picture, before it is made smaller.
pub fn paint(layer: Layer) -> Painted {
    let mut p = Painter::new(layer.is_bark());
    let r = &Luck::new(100 + layer as i32);
    match layer {
        Layer::BarkPine => bark_plates(&mut p, [hsl(16., 34., 34.), hsl(24., 22., 46.), hsl(12., 26., 11.)], 7, 4, 1.),
        Layer::BarkDark => bark_furrows(&mut p),
        Layer::BarkBirch => bark_birch(&mut p, r),
        Layer::BarkSmooth => bark_smooth(&mut p),
        Layer::Pine => pine(&mut p, r),
        Layer::CedarTop => frond(&mut p, r, &Frond { twigs: 17, reach: 218., lean: 0.92, needle: 9.5, width: 1.7, density: 0.62, hue: 142., sat: 15., light: 27., gap: 0.1 }),
        Layer::CedarSide => curtain(&mut p, r, &Curtain { twigs: 34, drop: 285., needle: 9.5, width: 1.7, density: 0.62, hue: 142., sat: 15., light: 26., gap: 0.05, crest: 24., forward: 0.35 }),
        Layer::FirTop => frond(&mut p, r, &Frond { twigs: 15, reach: 205., lean: 1.02, needle: 14., width: 2.3, density: 0.72, hue: 132., sat: 26., light: 15.5, gap: 0.04 }),
        Layer::FirSide => curtain(&mut p, r, &Curtain { twigs: 27, drop: 250., needle: 14., width: 2.3, density: 0.72, hue: 132., sat: 26., light: 15., gap: 0.02, crest: 18., forward: 0.6 }),
        Layer::Broad => spray(&mut p, r, &Spray { leaves: 520, long: 44., wide: 23., belly: 0.42, teeth: 0., hue: 92., sat: 40., light: 24., hang: 0.2, twigs: 11, rib: 1.35, fold: 0.3, thin: 0.75 }),
        Layer::Mango => spray(&mut p, r, &Spray { leaves: 430, long: 76., wide: 19., belly: 0.45, teeth: 0., hue: 108., sat: 38., light: 19., hang: 0.75, twigs: 10, rib: 1.5, fold: 0.35, thin: 0.5 }),
        Layer::Birch => spray(&mut p, r, &Spray { leaves: 760, long: 27., wide: 18., belly: 0.34, teeth: 0.5, hue: 82., sat: 48., light: 31., hang: 0.25, twigs: 15, rib: 1.25, fold: 0.2, thin: 0.95 }),
        Layer::Poplar => spray(&mut p, r, &Spray { leaves: 620, long: 34., wide: 29., belly: 0.28, teeth: 0.25, hue: 86., sat: 46., light: 30., hang: 0.35, twigs: 13, rib: 1.3, fold: 0.2, thin: 0.9 }),
        Layer::Eucalyptus => strands(&mut p, r, &Strands { count: 34, long: 330., leaf: 62., wide: 10.5, every: 11., hue: 112., sat: 19., light: 31., hang: 0.95 }),
        Layer::Willow => strands(&mut p, r, &Strands { count: 58, long: 420., leaf: 36., wide: 6.5, every: 7., hue: 82., sat: 36., light: 36., hang: 0.6 }),
        Layer::Blossom => blossom(&mut p, r),
        Layer::Rhododendron => rhododendron(&mut p, r),
        Layer::Thorn => thorn(&mut p, r),
        Layer::Bush => bush(&mut p, r),
        Layer::Fern => fern(&mut p, r),
        Layer::Grass => blades(&mut p, r, &Blades { count: 330, tall: 440., wide: 7.5, hue: 84., sat: 42., light: 28., lean: 0.5, dry: 0.16 }),
        Layer::Weeds => weeds(&mut p, r),
        Layer::Wheat => wheat(&mut p, r),
        Layer::Mustard => mustard(&mut p, r),
        Layer::Cane => blades(&mut p, r, &Blades { count: 120, tall: 490., wide: 17., hue: 86., sat: 42., light: 30., lean: 0.42, dry: 0.12 }),
        Layer::Flowers => flowers(&mut p, r),
    }
    let mut made = p.finish(if layer.is_bark() { 0.9 } else { 0.62 });
    if let Some(target) = layer.mean() {
        grade(&mut made, target);
    }
    made
}

/// Brings a picture to a mean colour, measured in light, and keeps what differs within it.
fn grade(made: &mut Painted, target: [f32; 3]) {
    let mut sum = [0f64; 4];
    for c in made.colour.iter().filter(|c| c[3] > 0.5) {
        for (s, v) in sum.iter_mut().zip([c[0], c[1], c[2], 1.]) {
            *s += f64::from(v);
        }
    }
    let share: [f32; 3] = std::array::from_fn(|k| target[k] / (sum[k] / sum[3].max(1.)).max(1e-4) as f32);
    for c in &mut made.colour {
        for k in 0..3 {
            c[k] = (c[k] * share[k]).min(0.95);
        }
    }
}

const S: f32 = SIDE as f32;
const WOOD: [f32; 3] = [28., 24., 22.];

fn wood(r: &Luck) -> Rgb {
    hsl(WOOD[0] + r.between(-6., 6.), WOOD[1] + r.between(-6., 6.), WOOD[2] + r.between(-4., 8.))
}

// ---- Conifers ----

/// How needles are set on their twigs.
struct Needles {
    long: f32,
    width: f32,
    /// Needles for each pixel of twig.
    density: f32,
    hue: f32,
    sat: f32,
    light: f32,
}

/// A twig with needles all along it, that bends from one direction to another. `height` lifts it over others.
#[allow(clippy::too_many_arguments)]
fn twig(p: &mut Painter, r: &Luck, from: [f32; 2], angle: f32, bend: f32, long: f32, thick: f32, height: f32, n: &Needles) -> [f32; 2] {
    let steps = (long / 14.).ceil().max(2.) as usize;
    let mut at = from;
    let brown = wood(r);
    let mut path = vec![(at, angle)];
    for k in 0..steps {
        let a = angle + bend * (k as f32 + 0.5) / steps as f32;
        let next = [at[0] + a.cos() * long / steps as f32, at[1] + a.sin() * long / steps as f32];
        let t = k as f32 / steps as f32;
        p.stroke(at, next, [thick * (1. - t * 0.7), thick * (0.93 - t * 0.7)], brown, brown, 0., height);
        at = next;
        path.push((at, a));
    }
    let count = (long * n.density * 2.) as usize;
    for i in 0..count {
        // From the tip back, so that outer needles lie over inner ones.
        let t = 1. - (i as f32 + r.next()) / count as f32;
        let k = (t * steps as f32).min(steps as f32 - 0.01);
        let ((a, _), (b, turn)) = (path[k as usize], path[k as usize + 1]);
        let f = k.fract();
        let root = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
        let side = r.side();
        // Needles lie forward near the tip and stand out farther back.
        let a = turn + side * (r.between(0.35, 1.15) * (1. - t * 0.35));
        let l = n.long * r.between(0.65, 1.15) * (1.08 - t * 0.35);
        let lift = r.next();
        let light = n.light * (0.62 + lift * 0.5 + t * 0.32);
        let hue = n.hue - t * 16. + r.between(-7., 7.);
        let low = hsl(hue, n.sat * 0.9, light * 0.72);
        let tip = hsl(hue - 6., n.sat + 4., light * 1.18);
        p.stroke(root, [root[0] + a.cos() * l, root[1] + a.sin() * l], [n.width, n.width * 0.55], low, tip, 0.35, height + 0.05 + lift * 0.12);
    }
    at
}

struct Frond {
    twigs: usize,
    /// Pixels that the longest twigs reach to the side.
    reach: f32,
    /// Angle between the stem and its twigs.
    lean: f32,
    needle: f32,
    width: f32,
    density: f32,
    hue: f32,
    sat: f32,
    light: f32,
    /// Bare share of the stem next to the trunk.
    gap: f32,
}

/// A flat branch from above.
fn frond(p: &mut Painter, r: &Luck, f: &Frond) {
    let n = Needles { long: f.needle, width: f.width, density: f.density, hue: f.hue, sat: f.sat, light: f.light };
    let end = S - 22.;
    let middle = S / 2.;
    p.stroke([-4., middle], [end, middle], [8.5, 2.2], wood(r), wood(r), 0., 0.35);
    // The twigs next to the trunk first, each pair over the one before.
    for i in 0..f.twigs {
        let t = f.gap + (1. - f.gap) * i as f32 / f.twigs as f32;
        let reach = f.reach * step(-0.12, 0.3, t - f.gap).min(1.) * (1.06 - t).powf(0.72);
        for side in [-1., 1.] {
            let angle = side * (f.lean + r.between(-0.14, 0.14) - t * 0.22);
            let long = reach * r.between(0.74, 1.08) / angle.abs().sin();
            let from = [t * end + r.between(-6., 6.), middle];
            let height = 0.2 + t * 0.25 + r.next() * 0.2;
            for k in 1..6 {
                let share = 0.12 + k as f32 * 0.15;
                let l = long * (0.5 - share * 0.42) * r.between(0.75, 1.15);
                if l < 16. {
                    continue;
                }
                let s = if k % 2 == 0 { side } else { -side };
                let at = [from[0] + angle.cos() * long * share, from[1] + angle.sin() * long * share];
                twig(p, r, at, angle + s * r.between(0.55, 0.85), -s * 0.3, l, 1.8, height - 0.08, &n);
            }
            twig(p, r, from, angle, -side * 0.22, long, 3., height, &n);
        }
    }
    let from = [end * (f.gap + 0.05), middle];
    twig(p, r, from, 0., 0., end - from[0], 2., 0.62, &n);
}

struct Curtain {
    twigs: usize,
    /// Pixels that the longest twigs hang down.
    drop: f32,
    needle: f32,
    width: f32,
    density: f32,
    hue: f32,
    sat: f32,
    light: f32,
    gap: f32,
    /// Height of what stands on top of the branch.
    crest: f32,
    /// How far twigs reach outward while they fall.
    forward: f32,
}

/// Where the branch itself runs in the picture of one from the side, from the top.
pub const SPINE: f32 = 0.17;

/// A branch from the side: a level stem with twigs that hang from it.
fn curtain(p: &mut Painter, r: &Luck, c: &Curtain) {
    let n = Needles { long: c.needle, width: c.width, density: c.density, hue: c.hue, sat: c.sat, light: c.light };
    let (end, y) = (S - 26., S * SPINE);
    p.stroke([-4., y], [end, y], [9., 2.2], wood(r), wood(r), 0., 0.3);
    for i in 0..c.twigs {
        // Twigs hang in no order, so that nothing looks like a comb.
        let t = c.gap + (1. - c.gap) * ((i as f32 * 0.618_034).fract() * 0.94 + 0.03);
        let long = c.drop * (0.3 + 0.7 * step(0., 0.35, t)) * (1.05 - t * 0.72) * r.between(0.5, 1.05);
        let from = [t * end, y];
        let height = 0.15 + r.next() * 0.45;
        let start = r.between(0.2, 0.75) * c.forward * 1.4;
        let angle = start.max(0.05) + (FRAC_PI_2 - start) * 0.42;
        let bend = FRAC_PI_2 - angle + r.between(-0.12, 0.2);
        let shade = Needles { light: n.light * (0.75 + height * 0.5), ..n };
        for k in 1..5 {
            let f = 0.1 + k as f32 * 0.17;
            let a = angle + bend * f * 0.5;
            let at = [from[0] + a.cos() * long * f, from[1] + a.sin() * long * f];
            let s = if (i + k) % 2 == 0 { 1. } else { -1. };
            twig(p, r, at, angle + bend * f + s * r.between(0.35, 0.7), -s * 0.35, long * (0.46 - f * 0.34) * r.between(0.8, 1.2), 1.7, height - 0.06, &shade);
        }
        twig(p, r, from, angle, bend, long, 2.6, height, &shade);
    }
    // Short shoots along the top.
    for i in 0..26 {
        let t = c.gap + (1. - c.gap) * (i as f32 + r.next()) / 26.;
        twig(p, r, [t * end, y], r.between(-1.15, -0.5), 0.4, c.crest * r.between(0.6, 1.1) * (1.1 - t * 0.5), 1.8, 0.6, &n);
    }
    twig(p, r, [end * (c.gap + 0.05), y], 0., 0.05, end * (0.95 - c.gap), 2., 0.65, &n);
}

/// Bunches of long needles at the ends of a few short twigs.
fn pine(p: &mut Painter, r: &Luck) {
    let bunches = [([0.36, 0.3], -0.55), ([0.4, 0.72], 0.6), ([0.6, 0.5], 0.05), ([0.55, 0.24], -0.75), ([0.56, 0.78], 0.8), ([0.66, 0.36], -0.35), ([0.66, 0.64], 0.35)];
    for (k, (at, _)) in bunches.iter().enumerate() {
        let root = [S * (0.1 + 0.05 * (k % 3) as f32), S * 0.5];
        p.stroke([-4., S * 0.5], root, [9., 7.], wood(r), wood(r), 0., 0.2);
        p.stroke(root, [at[0] * S, at[1] * S], [6.5, 4.], wood(r), hsl(30., 30., 34.), 0., 0.2);
    }
    for pass in 0..4 {
        for (at, angle) in bunches {
            for _ in 0..68 {
                // Each needle grows from the last stretch of its twig, forward and to all sides.
                let back = r.next() * 44.;
                let a = angle + r.side() * r.next().powf(0.75) * 1.75;
                let from = [at[0] * S - f32::cos(angle) * back, at[1] * S - f32::sin(angle) * back];
                let long = r.between(118., 172.) * (1. - (a - angle).abs() * 0.12);
                let fall = r.between(0.1, 0.42);
                let mid = [from[0] + a.cos() * long * 0.55, from[1] + a.sin() * long * 0.55];
                let b = a + fall * a.cos().signum() * 0.7;
                let light = 13. + pass as f32 * 5.5 + r.next() * 8.;
                let hue = r.between(76., 98.) - pass as f32 * 3.;
                let height = 0.15 + pass as f32 * 0.2 + r.next() * 0.1;
                let (low, tip) = (hsl(hue, 34., light * 0.8), hsl(hue - 6., 40., light * 1.25));
                let w = 2.3 - pass as f32 * 0.15;
                p.stroke(from, mid, [w, w], low, blend(low, tip, 0.5), 0.4, height);
                p.stroke(mid, [mid[0] + b.cos() * long * 0.45, mid[1] + b.sin() * long * 0.45], [w, 1.], blend(low, tip, 0.5), tip, 0.4, height);
            }
        }
    }
}

// ---- Leaves ----

struct Spray {
    leaves: usize,
    long: f32,
    wide: f32,
    belly: f32,
    teeth: f32,
    hue: f32,
    sat: f32,
    light: f32,
    /// How much leaves droop.
    hang: f32,
    twigs: usize,
    rib: f32,
    fold: f32,
    thin: f32,
}

/// Leaves on twigs that spread from the middle, lighter toward the outside and the top.
fn spray(p: &mut Painter, r: &Luck, s: &Spray) {
    let middle = S / 2.;
    let mut seats: Vec<([f32; 2], f32, f32)> = Vec::new();
    for i in 0..s.twigs {
        let a = (i as f32 + r.between(-0.3, 0.3)) / s.twigs as f32 * TAU;
        let long = (S / 2. - s.long * 1.12 - 6.) * r.between(0.74, 1.);
        let brown = wood(r);
        let mut at = [middle + a.cos() * 6., middle + a.sin() * 6.];
        let mut turn = a + r.between(-0.3, 0.3);
        let steps = 9;
        for k in 0..steps {
            turn += r.between(-0.16, 0.16) + (a - turn) * 0.3;
            let next = [at[0] + turn.cos() * long / steps as f32, at[1] + turn.sin() * long / steps as f32];
            let w = 4.2 * (1. - k as f32 / steps as f32 * 0.75);
            p.stroke(at, next, [w, w * 0.92], brown, brown, 0., 0.1);
            for _ in 0..2 {
                seats.push((at, turn, (k as f32 + 0.5) / steps as f32));
            }
            // Side twigs carry most of the leaves.
            if k > 1 {
                let side = if k % 2 == 0 { 1. } else { -1. };
                let b = turn + side * r.between(0.5, 0.95);
                let l = long * r.between(0.2, 0.34);
                let end = [at[0] + b.cos() * l, at[1] + b.sin() * l];
                p.stroke(at, end, [w * 0.6, 1.4], brown, brown, 0., 0.1);
                for f in [0.35, 0.6, 0.85, 1.] {
                    seats.push(([at[0] + b.cos() * l * f, at[1] + b.sin() * l * f], b, (k as f32 / steps as f32 + f * 0.25).min(1.)));
                }
            }
            at = next;
        }
        seats.push((at, turn, 1.));
    }
    for i in 0..s.leaves {
        let lift = i as f32 / s.leaves as f32;
        let (at, turn, out) = seats[(r.next() * seats.len() as f32) as usize % seats.len()];
        let mut a = turn + r.side() * r.between(0.15, 1.25);
        // Heavy leaves turn toward the ground.
        let (dx, dy) = (a.cos(), a.sin() + s.hang * r.between(0.6, 1.8));
        a = dy.atan2(dx);
        let size = r.between(0.72, 1.12);
        let light = s.light * (0.55 + lift * 0.42 + out * 0.2 + r.next() * 0.16 - a.sin() * 0.05);
        let hue = s.hue + r.between(-9., 9.) - lift * 6.;
        let colour = hsl(hue, s.sat + r.between(-6., 6.), light);
        p.leaf(&Leaf {
            at, angle: a, long: s.long * size, wide: s.wide * size * r.between(0.72, 1.05), belly: s.belly, teeth: s.teeth, colour, tip: hsl(hue - 5., s.sat, light * 1.12), rib: s.rib,
            fold: s.fold * r.between(0.5, 1.3), bow: r.between(-0.12, 0.12), thin: s.thin, height: 0.15 + lift * 0.75,
        });
    }
}

struct Strands {
    count: usize,
    long: f32,
    leaf: f32,
    wide: f32,
    /// Pixels between two leaves.
    every: f32,
    hue: f32,
    sat: f32,
    light: f32,
    /// How straight down leaves point, from 0 to 1.
    hang: f32,
}

/// Thin twigs that hang from a bough at the top.
fn strands(p: &mut Painter, r: &Luck, s: &Strands) {
    for i in 0..s.count {
        let lift = i as f32 / s.count as f32;
        let across = r.between(-1., 1.);
        let x0 = S / 2. + across * S * 0.34;
        let y0 = 22. + across.abs() * 60. + r.next() * 60.;
        let long = s.long * r.between(0.6, 1.) * (1. - across.abs() * 0.25);
        let lean = across * 0.24 + r.between(-0.1, 0.1);
        let steps = (long / s.every) as usize;
        let mut at = [x0, y0];
        let twig = hsl(34., 26., 32.);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let a = FRAC_PI_2 - lean * (1.6 - t * 1.4) + (t * 9. + i as f32).sin() * 0.05;
            let next = [at[0] + a.cos() * s.every, at[1] + a.sin() * s.every];
            p.stroke(at, next, [2.4 - t * 1.5, 2.3 - t * 1.5], twig, twig, 0.1, lift * 0.8);
            let side = if k % 2 == 0 { 1. } else { -1. };
            let light = s.light * (0.55 + lift * 0.5 + r.next() * 0.2);
            let hue = s.hue + r.between(-9., 9.);
            p.leaf(&Leaf {
                at: next, angle: a + side * r.between(0.2, 1.05) * (1.35 - s.hang), long: s.leaf * r.between(0.7, 1.1), wide: s.wide * r.between(0.75, 1.15), belly: 0.4, teeth: 0.,
                colour: hsl(hue, s.sat, light), tip: hsl(hue - 4., s.sat, light * 1.1), rib: 1.25, fold: 0.25, bow: side * r.between(0., 0.1), thin: 0.8, height: lift * 0.8 + 0.1,
            });
            at = next;
        }
    }
}

/// Five petals around a yellow heart.
fn blossom_at(p: &mut Painter, r: &Luck, at: [f32; 2], size: f32, petal: Rgb, tip: Rgb, height: f32) {
    let turn = r.next() * TAU;
    let squeeze = r.between(0.6, 1.);
    for k in 0..5 {
        let a = turn + k as f32 / 5. * TAU;
        p.leaf(&Leaf {
            at, angle: a, long: size * (0.6 + 0.4 * (squeeze + (1. - squeeze) * a.cos().abs())), wide: size * 0.92, belly: 0.62, teeth: 0., colour: petal, tip, rib: 1., fold: 0.1, bow: 0., thin: 0.9, height,
        });
    }
    for _ in 0..4 {
        let a = r.next() * TAU;
        let end = [at[0] + a.cos() * size * 0.28, at[1] + a.sin() * size * 0.28];
        p.stroke(at, end, [1.6, 1.8], hsl(48., 60., 62.), hsl(44., 85., 52.), 0.3, height + 0.05);
    }
}

fn blossom(p: &mut Painter, r: &Luck) {
    spray(p, r, &Spray { leaves: 330, long: 34., wide: 18., belly: 0.45, teeth: 0.4, hue: 86., sat: 42., light: 30., hang: 0.1, twigs: 12, rib: 1.25, fold: 0.25, thin: 0.9 });
    for i in 0..74 {
        // Blossom sits in bunches along the twigs.
        let a = i as f32 * 2.399_963;
        let d = (0.12 + 0.88 * (i as f32 + 0.5) / 74.).sqrt() * (S / 2. - 44.);
        let bunch = [S / 2. + a.cos() * d, S / 2. + a.sin() * d];
        for _ in 0..5 {
            let at = [bunch[0] + r.between(-20., 20.), bunch[1] + r.between(-20., 20.)];
            let pink = r.next();
            let light = r.between(86., 96.);
            p.stroke(bunch, at, [1.6, 1.2], hsl(90., 35., 34.), hsl(90., 35., 38.), 0.3, 0.6);
            if pink > 0.82 {
                // Buds are pink before they open.
                p.stroke(at, [at[0] + 1., at[1] - 3.], [8., 6.], hsl(344., 58., 70.), hsl(346., 62., 78.), 0.6, 0.9);
            } else {
                blossom_at(p, r, at, r.between(11., 15.), hsl(346., 26. * pink + 6., light - 2.), hsl(346., 52., light - pink * 6.), 0.85);
            }
        }
    }
}

/// Rosettes of long leathery leaves, some around a ball of red bells.
fn rhododendron(p: &mut Painter, r: &Luck) {
    let twigs = Spray { leaves: 90, long: 62., wide: 17., belly: 0.55, teeth: 0., hue: 104., sat: 30., light: 17., hang: 0.2, twigs: 9, rib: 1.5, fold: 0.3, thin: 0.4 };
    spray(p, r, &twigs);
    let seats: Vec<[f32; 2]> = (0..24)
        .map(|i| {
            let a = i as f32 * 2.399_963 + 0.4;
            let d = ((i as f32 + 0.6) / 24.).sqrt() * (S / 2. - 78.);
            [S / 2. + a.cos() * d, S / 2. + a.sin() * d]
        })
        .collect();
    for at in &seats {
        let count = 11;
        let turn = r.next() * TAU;
        for ring in 0..2 {
            for k in 0..count {
                let a = turn + (k as f32 + ring as f32 * 0.5 + r.between(-0.2, 0.2)) / count as f32 * TAU;
                let long = r.between(54., 78.) * (1. - ring as f32 * 0.22);
                let light = r.between(17., 25.) + ring as f32 * 4.;
                let hue = r.between(98., 116.);
                p.leaf(&Leaf {
                    at: *at, angle: a, long, wide: long * 0.27, belly: 0.58, teeth: 0., colour: hsl(hue, 32., light * 0.8), tip: hsl(hue - 6., 34., light * 1.05), rib: 1.6, fold: 0.35, bow: r.between(-0.08, 0.08),
                    thin: 0.4, height: 0.4 + ring as f32 * 0.12,
                });
            }
        }
    }
    for (i, at) in seats.iter().enumerate() {
        if i % 5 < 2 {
            for k in 0..17 {
                let a = k as f32 * 2.399_963;
                let d = (k as f32 / 17.).sqrt() * 27.;
                let bell = [at[0] + a.cos() * d, at[1] + a.sin() * d];
                let light = r.between(27., 42.) + (1. - d / 27.) * 6.;
                blossom_at(p, r, bell, r.between(12., 15.), hsl(r.between(348., 358.), 80., light), hsl(r.between(346., 356.), 78., light * 1.25), 0.85 + (1. - d / 27.) * 0.15);
            }
        }
    }
}

// ---- Small plants that stand on the lower edge ----

/// Whether a place lies in the round outline of a small plant, clear of the borders of its picture.
fn in_bush(at: [f32; 2]) -> bool {
    let (x, y) = ((at[0] - S / 2.) / (S / 2. - 30.), (S - at[1]) / (S - 40.));
    x * x + y * y < 1. && x.abs() < 0.24 + y * 1.5
}

/// A stem that divides again and again. Gives the places where leaves may sit.
#[allow(clippy::too_many_arguments)]
fn grow(p: &mut Painter, r: &Luck, at: [f32; 2], angle: f32, long: f32, order: usize, most: usize, dry: bool, out: &mut Vec<([f32; 2], f32)>) {
    let steps = 4;
    let mut here = at;
    let mut turn = angle;
    let tone = if dry { hsl(r.between(26., 36.), r.between(12., 22.), r.between(30., 46.)) } else { hsl(r.between(24., 34.), 26., r.between(18., 28.)) };
    let w = [6.5, 3.8, 2.4, 1.5][order.min(3)];
    for k in 0..steps {
        turn += r.between(-0.22, 0.22);
        let next = [here[0] + turn.cos() * long / steps as f32, here[1] + turn.sin() * long / steps as f32];
        if !in_bush(next) {
            return;
        }
        let t = k as f32 / steps as f32;
        p.stroke(here, next, [w * (1. - t * 0.35), w * (0.9 - t * 0.35)], tone, tone, 0., 0.1 + order as f32 * 0.08);
        here = next;
        out.push((here, turn));
        if order < most && k > 0 {
            for _ in 0..2 {
                let a = turn + r.side() * r.between(0.3, 0.85);
                grow(p, r, here, a, long * r.between(0.42, 0.68), order + 1, most, dry, out);
            }
        }
    }
}

/// Dry scrub with many bare twigs and few leaves.
fn thorn(p: &mut Painter, r: &Luck) {
    let mut seats = Vec::new();
    for i in 0..9 {
        let a = -FRAC_PI_2 + (i as f32 - 4.) / 4. * 0.95 + r.between(-0.1, 0.1);
        grow(p, r, [S / 2. + (i as f32 - 4.) * 9., S + 3.], a, r.between(200., 260.) * (1. - (a + FRAC_PI_2).abs() * 0.2), 0, 3, true, &mut seats);
    }
    for (at, turn) in seats {
        if r.next() < 0.45 {
            continue;
        }
        let light = r.between(24., 46.);
        let hue = r.between(62., 96.);
        p.leaf(&Leaf {
            at, angle: turn + r.between(-1.2, 1.2), long: r.between(12., 21.), wide: r.between(5., 9.), belly: 0.5, teeth: 0., colour: hsl(hue, 20., light), tip: hsl(hue, 24., light * 1.1), rib: 1.1, fold: 0.2,
            bow: 0., thin: 0.7, height: 0.3 + r.next() * 0.6,
        });
    }
}

/// A leafy bush.
fn bush(p: &mut Painter, r: &Luck) {
    let mut seats = Vec::new();
    for i in 0..8 {
        let a = -FRAC_PI_2 + (i as f32 - 3.5) / 3.5 * 0.95 + r.between(-0.1, 0.1);
        grow(p, r, [S / 2. + (i as f32 - 3.5) * 10., S + 3.], a, r.between(215., 270.) * (1. - (a + FRAC_PI_2).abs() * 0.2), 0, 2, false, &mut seats);
    }
    for pass in 0..5 {
        for (at, turn) in &seats {
            if r.next() < 0.3 {
                continue;
            }
            let lift = (pass as f32 + r.next()) / 5.;
            let light = 12. + lift * 21. + (1. - at[1] / S) * 7.;
            let hue = r.between(84., 106.) - lift * 6.;
            p.leaf(&Leaf {
                at: [at[0] + r.between(-9., 9.), at[1] + r.between(-9., 9.)], angle: turn + r.side() * r.between(0.2, 1.4), long: r.between(24., 40.), wide: r.between(12., 19.), belly: 0.42, teeth: 0.4,
                colour: hsl(hue, 38., light), tip: hsl(hue - 5., 40., light * 1.12), rib: 1.35, fold: 0.3, bow: r.between(-0.1, 0.1), thin: 0.75, height: 0.15 + lift * 0.8,
            });
        }
    }
}

/// Fronds that arch out from one root.
fn fern(p: &mut Painter, r: &Luck) {
    for i in 0..13 {
        let order = [6, 7, 5, 8, 4, 9, 3, 10, 2, 11, 1, 12, 0][i] as f32;
        let out = (order - 6.) / 6.;
        let lift = i as f32 / 13.;
        let mut at = [S / 2. + out * 14., S + 2.];
        let mut a = -FRAC_PI_2 + out * 0.62;
        let long = r.between(320., 405.) * (1. - out.abs() * 0.4);
        let steps = 40;
        let fall = out * 0.75 + r.between(-0.12, 0.12);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            a += fall / steps as f32 * (0.6 + t * 1.6);
            let next = [at[0] + a.cos() * long / steps as f32, at[1] + a.sin() * long / steps as f32];
            p.stroke(at, next, [3.6 - t * 2.6, 3.5 - t * 2.6], hsl(74., 34., 28.), hsl(80., 38., 34.), 0.3, 0.2 + lift * 0.6);
            at = next;
            let size = 66. * step(0.06, 0.4, t) * (1. - t).powf(0.75) + 4.;
            for side in [-1., 1.] {
                let light = 21. + lift * 11. + t * 6. + r.next() * 4.;
                let hue = r.between(86., 100.);
                p.leaf(&Leaf {
                    at, angle: a + side * 1.22, long: size * r.between(0.88, 1.05), wide: 12.5, belly: 0.25, teeth: 0.85, colour: hsl(hue, 42., light * 0.85), tip: hsl(hue - 6., 46., light * 1.15), rib: 1.25,
                    fold: 0.2, bow: side * -0.05, thin: 0.9, height: 0.25 + lift * 0.65,
                });
            }
        }
    }
}

struct Blades {
    count: usize,
    tall: f32,
    wide: f32,
    hue: f32,
    sat: f32,
    light: f32,
    lean: f32,
    /// Share of dry, yellow blades.
    dry: f32,
}

/// One blade of grass that bends over. Gives its tip and the direction there.
#[allow(clippy::too_many_arguments)]
fn blade(p: &mut Painter, x: f32, tall: f32, lean: f32, wide: f32, low: Rgb, top: Rgb, height: f32) -> ([f32; 2], f32) {
    let steps = 9;
    let mut at = [x, S + 3.];
    let mut a = -FRAC_PI_2 + lean * 0.35;
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        a += lean * 1.5 * (0.35 + t) / steps as f32;
        let next = [at[0] + a.cos() * tall / steps as f32, at[1] + a.sin() * tall / steps as f32];
        let w = |t: f32| wide * (1. - t.powf(1.7) * 0.92) * (0.65 + t * 0.35).min(1.);
        p.stroke(at, next, [w(t), w(t + 1. / steps as f32)], blend(low, top, t), blend(low, top, t + 1. / steps as f32), 0.85, height + t * 0.1);
        at = next;
    }
    (at, a)
}

fn blades(p: &mut Painter, r: &Luck, b: &Blades) {
    for i in 0..b.count {
        let lift = i as f32 / b.count as f32;
        let out = r.between(-1., 1.);
        let x = S / 2. + out * S * 0.33;
        // The tallest stand in the middle, so that clumps do not end in a wall.
        let tall = b.tall * r.between(0.45, 1.) * (1. - out * out * 0.42);
        let lean = out * b.lean * 0.45 + r.between(-b.lean, b.lean) * 0.6;
        let dry = r.next() < b.dry;
        let (hue, sat) = if dry { (r.between(44., 56.), 36.) } else { (b.hue + r.between(-9., 9.), b.sat + r.between(-6., 6.)) };
        let light = (b.light + if dry { 14. } else { 0. }) * (0.66 + lift * 0.42 + r.next() * 0.14);
        blade(p, x, tall, lean, b.wide * r.between(0.65, 1.15), hsl(hue - 4., sat * 0.8, light * 0.5), hsl(hue - 8., sat, light * 1.15), 0.1 + lift * 0.7);
    }
}

fn weeds(p: &mut Painter, r: &Luck) {
    blades(p, r, &Blades { count: 150, tall: 330., wide: 6.5, hue: 80., sat: 36., light: 28., lean: 0.5, dry: 0.25 });
    // Broad leaves on stems among the grass.
    for i in 0..30 {
        let lift = i as f32 / 30.;
        let out = r.between(-0.9, 0.9);
        let tall = r.between(210., 430.) * (1. - out * out * 0.35);
        let lean = out * 0.35 + r.between(-0.12, 0.12);
        let x = S / 2. + out * S * 0.33;
        let hue = r.between(78., 104.);
        let (tip, a) = blade(p, x, tall, lean, 4.6, hsl(hue, 30., 20.), hsl(hue, 32., 34.), 0.3 + lift * 0.3);
        for k in 0..9 {
            let t = 0.2 + k as f32 * 0.09;
            let at = [x + (tip[0] - x) * t.powf(1.35), S - (S - tip[1]) * t];
            let side = if k % 2 == 0 { 1. } else { -1. };
            let light = r.between(24., 36.) * (0.75 + lift * 0.35);
            p.leaf(&Leaf {
                at, angle: a + side * r.between(0.7, 1.25), long: r.between(34., 62.) * (1.15 - t * 0.6), wide: r.between(13., 21.), belly: 0.38, teeth: 0.6, colour: hsl(hue, 36., light), tip: hsl(hue - 6., 38., light * 1.1),
                rib: 1.35, fold: 0.3, bow: side * 0.08, thin: 0.8, height: 0.4 + lift * 0.4,
            });
        }
        if i % 4 == 0 {
            for _ in 0..9 {
                let at = [tip[0] + r.between(-13., 13.), tip[1] + r.between(-9., 13.)];
                p.stroke(at, [at[0] + 2., at[1] - 3.], [6., 5.], hsl(60., 26., 62.), hsl(56., 30., 74.), 0.6, 0.95);
            }
        }
    }
}

fn wheat(p: &mut Painter, r: &Luck) {
    for i in 0..150 {
        let lift = i as f32 / 150.;
        let x = S * r.between(0.05, 0.95);
        let hue = r.between(76., 92.);
        let light = 24. + lift * 12.;
        blade(p, x, r.between(200., 340.), r.between(-0.75, 0.75), r.between(6., 9.), hsl(hue, 34., light * 0.45), hsl(hue - 4., 42., light), 0.1 + lift * 0.5);
        if i % 2 == 0 {
            continue;
        }
        let tall = r.between(270., 405.);
        let (tip, a) = blade(p, x + r.between(-9., 9.), tall, r.between(-0.2, 0.2), 4.2, hsl(hue, 30., light * 0.5), hsl(hue - 10., 36., light * 1.25), 0.3 + lift * 0.4);
        // An ear of grains in two rows, each with a long bristle.
        for k in 0..9 {
            let at = [tip[0] + a.cos() * k as f32 * 6., tip[1] + a.sin() * k as f32 * 6.];
            for side in [-1., 1.] {
                let b = a + side * 0.42;
                let tone = hsl(r.between(58., 74.), 40., r.between(44., 58.));
                p.stroke(at, [at[0] + b.cos() * 34., at[1] + b.sin() * 34.], [1.2, 0.7], tone, tone, 0.6, 0.6 + lift * 0.3);
                p.leaf(&Leaf { at, angle: b, long: 13., wide: 7.5, belly: 0.45, teeth: 0., colour: tone, tip: hsl(56., 44., 60.), rib: 0.9, fold: 0.3, bow: 0., thin: 0.4, height: 0.65 + lift * 0.3 });
            }
        }
    }
}

fn mustard(p: &mut Painter, r: &Luck) {
    for i in 0..64 {
        let lift = i as f32 / 64.;
        let x = S * r.between(0.06, 0.94);
        let tall = r.between(330., 455.);
        let hue = r.between(82., 100.);
        let light = 25. + lift * 9.;
        let (tip, a) = blade(p, x, tall, r.between(-0.3, 0.3), 5.5, hsl(hue, 30., light * 0.55), hsl(hue - 6., 36., light * 1.1), 0.2 + lift * 0.4);
        for k in 0..7 {
            let t = 0.12 + k as f32 * 0.1;
            let at = [x + (tip[0] - x) * t.powf(1.3), S - (S - tip[1]) * t];
            let side = if k % 2 == 0 { 1. } else { -1. };
            p.leaf(&Leaf {
                at, angle: a + side * r.between(0.6, 1.1), long: r.between(44., 76.) * (1.2 - t), wide: r.between(16., 25.), belly: 0.6, teeth: 0.7, colour: hsl(hue, 34., light * 0.9), tip: hsl(hue, 36., light * 1.1), rib: 1.4, fold: 0.3,
                bow: side * 0.08, thin: 0.75, height: 0.3 + lift * 0.4,
            });
        }
        // Flowers on short side stems near the top.
        for k in 0..5 {
            let side = if k % 2 == 0 { 1. } else { -1. };
            let root = [tip[0] - a.cos() * k as f32 * 20., tip[1] - a.sin() * k as f32 * 20.];
            let b = a + side * r.between(0.3, 0.7) * f32::from(k > 0);
            let end = [root[0] + b.cos() * (20. + k as f32 * 9.), root[1] + b.sin() * (20. + k as f32 * 9.)];
            p.stroke(root, end, [2.6, 2.], hsl(hue, 34., light), hsl(hue, 38., light * 1.2), 0.5, 0.6 + lift * 0.2);
            for _ in 0..13 {
                let at = [end[0] + r.between(-14., 14.), end[1] + r.between(-13., 15.)];
                let c = hsl(r.between(48., 56.), 92., r.between(46., 60.));
                p.leaf(&Leaf { at, angle: r.next() * TAU, long: 11., wide: 10., belly: 0.6, teeth: 0., colour: c, tip: hsl(54., 94., 62.), rib: 1., fold: 0.2, bow: 0., thin: 0.85, height: 0.75 + lift * 0.2 });
            }
        }
    }
}

/// Flowers of the high meadows: primulas, buttercups and daisies on thin stems among short grass.
fn flowers(p: &mut Painter, r: &Luck) {
    blades(p, r, &Blades { count: 170, tall: 280., wide: 6.5, hue: 88., sat: 42., light: 28., lean: 0.55, dry: 0.08 });
    for i in 0..30 {
        let lift = i as f32 / 30.;
        let out = r.between(-0.95, 0.95);
        let x = S / 2. + out * S * 0.34;
        let (tip, _) = blade(p, x, r.between(210., 420.) * (1. - out * out * 0.3), out * 0.35 + r.between(-0.15, 0.15), 3.6, hsl(92., 34., 18.), hsl(86., 38., 34.), 0.5);
        let tip = [tip[0].clamp(22., S - 22.), tip[1]];
        match i % 5 {
            0 | 1 => {
                for k in 0..7 {
                    let a = k as f32 * 2.4;
                    let at = [tip[0] + a.cos() * 14. * f32::from(k > 0), tip[1] + a.sin() * 12. * f32::from(k > 0)];
                    let c = r.between(58., 68.);
                    blossom_at(p, r, at, 11., hsl(292., 42., c), hsl(300., 46., c + 10.), 0.8 + lift * 0.15);
                }
            }
            2 | 3 => blossom_at(p, r, tip, 19., hsl(50., 92., 50.), hsl(54., 95., 60.), 0.9),
            _ => {
                for k in 0..13 {
                    let a = k as f32 / 13. * TAU;
                    p.leaf(&Leaf { at: tip, angle: a, long: 21., wide: 7., belly: 0.6, teeth: 0., colour: hsl(210., 12., 86.), tip: hsl(220., 16., 95.), rib: 1., fold: 0.1, bow: 0., thin: 0.8, height: 0.85 });
                }
                p.stroke(tip, [tip[0] + 0.5, tip[1]], [11., 11.], hsl(46., 90., 48.), hsl(46., 90., 48.), 0.2, 0.95);
            }
        }
    }
}

// ---- Bark ----

/// Value noise that repeats after `nx` cells across and `ny` cells down.
fn tiled(x: f32, y: f32, nx: i32, ny: i32, seed: i32) -> f32 {
    let (fx, fy) = (x * nx as f32, y * ny as f32);
    let (ix, iy) = (fx.floor(), fy.floor());
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (ux, uy) = (smooth(fx - ix), smooth(fy - iy));
    let h = |a: i32, b: i32| hash2((ix as i32 + a).rem_euclid(nx), (iy as i32 + b).rem_euclid(ny), seed) as f32;
    let (a, b) = (h(0, 0) + (h(1, 0) - h(0, 0)) * ux, h(0, 1) + (h(1, 1) - h(0, 1)) * ux);
    a + (b - a) * uy
}

fn layers(x: f32, y: f32, nx: i32, ny: i32, seed: i32) -> f32 {
    (0..4).map(|o| tiled(x, y, nx << o, ny << o, seed + o) * 0.5f32.powi(o)).sum::<f32>() / 1.875
}

/// Distance to the nearest border between irregular cells, and the luck of the cell.
fn cells(x: f32, y: f32, nx: i32, ny: i32, seed: i32) -> (f32, f32) {
    let (fx, fy) = (x * nx as f32, y * ny as f32);
    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
    let mut near = [(9f32, 0f32); 2];
    for j in -2..=2 {
        for i in -2..=2 {
            let (a, b) = ((ix + i).rem_euclid(nx), (iy + j).rem_euclid(ny));
            let (dx, dy) = (fx - (ix + i) as f32 - hash2(a, b, seed) as f32, fy - (iy + j) as f32 - hash2(a, b, seed + 1) as f32);
            let d = (dx * dx + dy * dy).sqrt();
            if d < near[0].0 {
                near = [(d, hash2(a, b, seed + 2) as f32), near[0]];
            } else if d < near[1].0 {
                near[1].0 = d;
            }
        }
    }
    (near[1].0 - near[0].0, near[0].1)
}

/// Thick plates with deep cracks between them, as on an old chir pine.
fn bark_plates(p: &mut Painter, [plate, pale, crack]: [Rgb; 3], nx: i32, ny: i32, rough: f32) {
    p.fill(|x, y| {
        let warp = |s: i32| (layers(x, y, 6, 4, s) - 0.5) * 0.11;
        let (edge, luck) = cells(x + warp(20), y + warp(30), nx, ny, 40);
        let (small, _) = cells(x + warp(24), y + warp(34), nx * 3, ny * 2, 50);
        let deep = 1. - step(0.02, 0.26, edge);
        let flake = 1. - step(0., 0.16, small);
        let grain = layers(x, y, 24, 7, 60);
        let colour = blend(blend(plate, pale, step(0.35, 0.85, luck * 0.6 + grain * 0.5)), crack, (deep * 0.95 + flake * 0.35).min(1.));
        let k = 0.7 + grain * 0.6;
        (colour.map(|c| c * k), (1. - deep) * 0.8 - flake * 0.12 * rough + grain * 0.14)
    });
    p.emboss(2.2);
}

/// Long ridges that part and meet again, for deodars, firs and broadleaf trees.
fn bark_furrows(p: &mut Painter) {
    let (ridge, pale, deep) = (hsl(28., 15., 35.), hsl(34., 12., 48.), hsl(22., 20., 10.));
    p.fill(|x, y| {
        let bend = (layers(x, y, 3, 2, 70) - 0.5) * 0.24 + (layers(x, y, 9, 5, 74) - 0.5) * 0.06;
        let wave = |n: f32, shift: f32| 1. - ((x + bend) * n + shift).fract().mul_add(2., -1.).abs();
        let furrow = wave(11., 0.) * 0.65 + (1. - (((x - bend) * 7.).fract() * 2. - 1.).abs()) * 0.35;
        let cross = step(0.62, 0.8, layers(x, y, 8, 14, 80));
        let grain = layers(x, y, 40, 6, 90);
        let high = (step(0.18, 0.62, furrow) * (1. - cross * 0.4)).clamp(0., 1.);
        let colour = blend(deep, blend(ridge, pale, step(0.45, 0.75, grain)), high);
        let moss = step(0.62, 0.78, layers(x, y, 4, 4, 95)) * high * 0.35;
        (blend(colour, hsl(76., 22., 30.), moss).map(|c| c * (0.75 + grain * 0.5)), high * 0.75 + grain * 0.16)
    });
    p.emboss(2.);
}

/// White bark that peels in bands, with dark scars across.
fn bark_birch(p: &mut Painter, r: &Luck) {
    let (white, buff, pink) = (hsl(36., 14., 80.), hsl(30., 30., 66.), hsl(18., 34., 56.));
    p.fill(|x, y| {
        let band = layers(x, y, 2, 13, 110);
        let grain = layers(x, y, 10, 48, 120);
        let peel = step(0.6, 0.72, layers(x, y, 3, 9, 130));
        let colour = blend(blend(white, buff, step(0.4, 0.75, band)), pink, peel * 0.6);
        (colour.map(|c| c * (0.8 + grain * 0.3)), 0.5 + peel * 0.12 + grain * 0.08)
    });
    for _ in 0..150 {
        let (x, y) = (r.next() * S, r.next() * S);
        let long = r.between(9., 52.);
        let tone = hsl(22., 16., r.between(12., 30.));
        p.stroke([x, y], [x + long, y + r.between(-2., 2.)], [r.between(2., 4.5), 1.5], tone, tone, 0., 0.35);
    }
    for _ in 0..5 {
        // Scars of lost branches.
        let (x, y) = (r.next() * S, r.next() * S);
        let long = r.between(26., 60.);
        for k in 0..7 {
            let (at, tone) = (y + (k as f32 - 3.) * 3.2, hsl(20., 18., r.between(9., 17.)));
            let half = long * (1. - ((k as f32 - 2.5) / 5.).powi(2)) * r.between(0.8, 1.1);
            p.stroke([x - half, at + half * 0.12], [x, at], [2., 4.4], tone, tone, 0., 0.15);
            p.stroke([x, at], [x + half, at + half * 0.12], [4.4, 2.], tone, tone, 0., 0.15);
        }
    }
    p.emboss(1.6);
}

/// Smooth bark in patches of cream, grey and tan, for eucalyptus and poplar.
fn bark_smooth(p: &mut Painter) {
    let tones = [hsl(38., 20., 73.), hsl(34., 12., 64.), hsl(28., 17., 60.), hsl(54., 11., 67.)];
    p.fill(|x, y| {
        let warp = (layers(x, y, 4, 3, 140) - 0.5) * 0.2;
        let (edge, luck) = cells(x + warp, y + warp * 0.6, 4, 3, 150);
        let grain = layers(x, y, 30, 5, 160);
        let tone = tones[(luck * 3.99) as usize];
        let colour = blend(tone, tones[1], (1. - step(0., 0.12, edge)) * 0.5);
        (colour.map(|c| c * (0.8 + grain * 0.34)), 0.5 + luck * 0.16 + grain * 0.05)
    });
    p.emboss(1.5);
}
