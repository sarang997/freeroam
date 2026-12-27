//! Decides what the land looks like, from its real cover, height, steepness and region.
use super::rows::Rows;
use std::cell::RefCell;
use world::noise::{js_round, js_sign, smoothstep, value_noise};
use world::{dryness_at, field_at, Built, Cover, Crop, Land, RoadKind, Survey, FAR, REAL_HEIGHT, ROAD_STEP};

type Rgb = [f64; 3];

/// Colours as they would be mixed for a painting, in sRGB.
mod c {
    use super::Rgb;
    macro_rules! colours {
        ($($name:ident = $r:literal, $g:literal, $b:literal;)*) => { $(pub const $name: Rgb = [$r as f64, $g as f64, $b as f64];)* };
    }
    colours! {
        NEEDLES = 104, 84, 56; LEAF_LITTER = 98, 88, 54; PINES = 66, 80, 40; CEDARS = 40, 56, 38; BROADLEAF = 72, 90, 44; BIRCH = 96, 104, 62; BLOOM = 176, 166, 150;
        SCRUB = 116, 112, 68; PLAINS_GRASS = 128, 128, 72; HILL_GRASS = 112, 126, 62; MEADOW = 138, 146, 80; DRY_GRASS = 156, 136, 92;
        SOIL = 138, 110, 78; DARK_SOIL = 112, 88, 62; WHEAT = 86, 118, 42; RIPENING = 142, 144, 66; MUSTARD = 206, 180, 42; CANE = 118, 142, 64; STUBBLE = 180, 158, 104; BUND = 122, 118, 70;
        TOWN = 134, 124, 108; ROOF = 178, 172, 162; TIN = 120, 142, 152; RUST = 150, 96, 70;
        ROCK = 128, 120, 108; DARK_ROCK = 96, 90, 84; SCREE = 146, 134, 118; OCHRE = 170, 138, 98; UMBER = 130, 100, 76; SANDSTONE = 188, 164, 124; SLATE = 116, 104, 104;
        STONES = 148, 146, 139; SAND = 160, 151, 131; SILT = 134, 129, 116; BED = 84, 86, 72; MARSH = 96, 108, 60; LICHEN = 130, 122, 82;
        VERGE = 121, 111, 95; TARMAC = 92, 91, 90; TRACK = 152, 130, 100; MASONRY = 138, 132, 122; CUT = 126, 103, 78;
    }
}

/// Colours and kinds of ground for the inside of a survey, which has one extra sample around its edge.
#[derive(Default)]
pub struct Painting {
    /// Red, green, blue in sRGB, and how snowy the place is from 1,500 to 5,500 real metres.
    pub colour: Vec<[u8; 4]>,
    /// Shares of rock, loose stones, bare earth and fallen needles. Whatever is left is grass.
    pub ground: Vec<[u8; 4]>,
    /// What the loose ground is like, which the original did not tell apart: how much of it is sand, how much of the
    /// stones a river has rolled, how much of them fell from a slope instead of coming from a crusher, and how soft the
    /// earth is.
    pub kinds: Vec<[u8; 4]>,
    /// What grows at each sample, times 32, plus how densely from 0 to 31. Only made on request.
    pub growth: Option<Vec<u8>>,
}

/// What grows low on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Growth {
    None = 0,
    Grass = 1,
    Weeds = 2,
    Wheat = 3,
    Mustard = 4,
    Cane = 5,
    Ripe = 6,
    Fern = 7,
}

/// Real metres that the alpha channel of the colours covers.
pub const SNOW_FROM: f64 = 1500.0;
pub const SNOW_TO: f64 = 5500.0;

/// How a survey is painted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Brush {
    /// 0 where trees and houses are drawn one by one, and 1 where the ground has to stand in for them.
    pub far: f64,
    /// The road itself is drawn later, over the bare earth that is painted here.
    pub lines: bool,
    /// Also tells what grows.
    pub growing: bool,
}

struct Mix(Rgb);

impl Mix {
    #[inline(always)]
    fn to(&mut self, c: Rgb, share: f64) {
        for (v, c) in self.0.iter_mut().zip(c) {
            *v += (c - *v) * share;
        }
    }
}

/// Patterns that every sample needs.
struct Patterns {
    broad: Rows,
    middle: Rows,
    small: Rows,
    ragged: [Rows; 4],
    snow: [Rows; 2],
}

impl Patterns {
    const fn new() -> Self {
        Self {
            broad: Rows::new(0.0061, 501),
            middle: Rows::new(0.034, 502),
            small: Rows::new(0.19, 503),
            ragged: [Rows::new(0.083, 331), Rows::new(0.31, 332), Rows::new(0.083, 333), Rows::new(0.31, 334)],
            snow: [Rows::new(0.013, 401), Rows::new(0.071, 402)],
        }
    }

    fn each(&mut self, mut f: impl FnMut(&mut Rows)) {
        f(&mut self.broad);
        f(&mut self.middle);
        f(&mut self.small);
        self.ragged.iter_mut().chain(&mut self.snow).for_each(f);
    }
}

thread_local! {
    static PATTERNS: RefCell<Patterns> = const { RefCell::new(Patterns::new()) };
}

pub fn paint(land: &Land, s: &Survey, brush: Brush) -> Painting {
    let mut out = Painting::default();
    PATTERNS.with_borrow_mut(|p| paint_with(land, s, brush, p, &mut out));
    out
}

/// `Uint8Array` cuts off whatever follows the point.
#[inline(always)]
fn byte(v: f64) -> u8 {
    v as u8
}

fn paint_with(land: &Land, s: &Survey, Brush { far, lines, growing }: Brush, p: &mut Patterns, out: &mut Painting) {
    let inner = s.side - 2;
    let (height, step, side) = (&s.height, s.step, s.side);
    let all = inner * inner;
    out.colour.reserve_exact(all);
    out.ground.reserve_exact(all);
    out.kinds.reserve_exact(all);
    let mut growth = growing.then(|| Vec::with_capacity(all));
    p.each(|r| r.aim(s.x0 + step, step, inner));
    for j in 0..inner {
        let z = s.z0 + (j + 1) as f64 * step;
        p.each(|r| r.go(z));
        for i in 0..inner {
            let k = (j + 1) * side + i + 1;
            let x = s.x0 + (i + 1) as f64 * step;
            let h = |k: usize| f64::from(height[k]);
            let y = h(k);
            let real = y * REAL_HEIGHT;
            let gx = (h(k + 1) - h(k - 1)) / (2.0 * step);
            let gz = (h(k + side) - h(k - side)) / (2.0 * step);
            let steep = (gx * gx + gz * gz).sqrt();
            // North is toward smaller z, so land that rises to the south faces north.
            let north = gz / (1.0 + steep);
            // Hollows hold water and shade, and ridges dry out.
            let hollow = (((h(k + 1) + h(k - 1) + h(k + side) + h(k - side) - 4.0 * y) / step) * 1.6).clamp(-1.0, 1.0);
            let (broad, middle) = (p.broad.out[i], p.middle.out[i]);
            let small = if step < 6.0 { p.small.out[i] } else { 0.5 };
            let dry = dryness_at(x, z);
            let natural = f64::from(s.slope[k]);
            let cover = land.use_at(x, z, y, natural);
            let lush = (0.5 + (broad - 0.5) * 1.1 + hollow * 0.35 + north * 0.5 - dry * 0.7).clamp(0.0, 1.0);

            let mut m = Mix([0.0; 3]);
            let (mut stones, mut soil, mut litter) = (0.0, 0.0, 0.0);
            // Sand, rounded stones, fallen stones and mud.
            let mut kinds = [0.0, 0.0, 1.0, 0.0];
            let mut grows = Growth::Grass;
            let mut dense = 0.0;
            match cover {
                Cover::Trees => {
                    // Pine below about 1,900 m, cedar and fir above, broadleaf trees on the plains and along streams.
                    let high = smoothstep(1700.0, 2300.0, real + (middle - 0.5) * 500.0);
                    let low = 1.0 - smoothstep(550.0, 1000.0, real + (middle - 0.5) * 300.0);
                    m.0 = c::NEEDLES;
                    m.to(c::LEAF_LITTER, low.max(lush * 0.5));
                    litter = 0.85;
                    grows = Growth::Fern;
                    dense = (lush - 0.25).max(0.0) * 0.75;
                    if far > 0.0 {
                        let mut crowns = Mix(c::PINES);
                        crowns.to(c::CEDARS, high);
                        crowns.to(c::BROADLEAF, low);
                        crowns.to(c::BIRCH, smoothstep(3000.0, 3500.0, real) * 0.6);
                        let crown = 0.78 + middle * 0.3 + small * 0.14;
                        m.to(crowns.0.map(|v| v * crown), far * 0.92);
                    }
                }
                Cover::Orchard => {
                    // Mown grass under rows of apple trees, white with blossom in spring.
                    m.0 = c::HILL_GRASS;
                    m.to(c::LEAF_LITTER, 0.2);
                    soil = 0.2;
                    dense = 0.95;
                    if far > 0.0 {
                        m.to(if small > 0.45 { c::BLOOM } else { c::BROADLEAF }, far * 0.62);
                    }
                }
                Cover::Shrub => {
                    m.0 = c::SCRUB;
                    m.to(c::HILL_GRASS, lush * 0.6);
                    m.to(c::DRY_GRASS, dry * 0.7);
                    soil = 0.22 + dry * 0.3;
                    grows = Growth::Weeds;
                    dense = 0.35 + lush * 0.5 - dry * 0.4;
                }
                Cover::Crops => {
                    if real < 420.0 && natural < 0.09 {
                        let f = field_at(x, z);
                        (m.0, soil) = match f.crop {
                            Crop::Wheat => (c::WHEAT, 0.3),
                            Crop::Mustard => (c::MUSTARD, 0.25),
                            Crop::Cane => (c::CANE, 0.3),
                            Crop::Stubble => (c::STUBBLE, 0.75),
                            Crop::Ploughed => (c::SOIL, 1.0),
                            Crop::Fallow => (c::PLAINS_GRASS, 0.4),
                        };
                        match f.crop {
                            Crop::Wheat => m.to(c::RIPENING, f.tint * 0.55),
                            Crop::Mustard => m.to(c::WHEAT, 0.18 + f.tint * 0.3),
                            Crop::Ploughed => m.to(c::DARK_SOIL, f.tint * 0.7),
                            Crop::Fallow => m.to(c::DRY_GRASS, f.tint),
                            _ => {}
                        }
                        (grows, dense) = match f.crop {
                            _ if f.edge < 0.75 => (Growth::Grass, 0.8),
                            Crop::Wheat => (if f.tint > 0.72 { Growth::Ripe } else { Growth::Wheat }, 1.0),
                            Crop::Mustard => (Growth::Mustard, 1.0),
                            Crop::Cane => (Growth::Cane, 1.0),
                            Crop::Fallow => (Growth::Weeds, 0.55),
                            Crop::Stubble => (Growth::Grass, 0.12),
                            Crop::Ploughed => (Growth::Grass, 0.0),
                        };
                        let bank = 1.0 - smoothstep(0.5 + step * 0.3, 1.1 + step * 0.8, f.edge);
                        m.to(c::BUND, bank * (2.0 / step).min(1.0) * 0.85);
                        soil *= 1.0 - bank * 0.7;
                    } else {
                        // Hill terraces, each one sown on its own.
                        let strip = value_noise(x * 0.027, z * 0.027 + y * 0.31, 504);
                        m.0 = if strip < 0.52 { c::WHEAT } else if strip < 0.66 { c::RIPENING } else if strip < 0.8 { c::SOIL } else { c::HILL_GRASS };
                        m.to(c::HILL_GRASS, 0.25);
                        m.to(c::DRY_GRASS, dry * 0.45);
                        soil = 0.45;
                        grows = if strip < 0.52 { Growth::Wheat } else if strip < 0.66 { Growth::Ripe } else { Growth::Grass };
                        dense = if strip < 0.66 { 1.0 } else if strip < 0.8 { 0.05 } else { 0.9 };
                    }
                }
                Cover::Built => {
                    m.0 = c::TOWN;
                    m.to(c::SOIL, 0.3 + small * 0.2);
                    // Yards in the hills are green, with paths trodden between them. On the plains they are dust.
                    let yard = smoothstep(0.3, 0.62, middle * 0.6 + small * 0.4 + (lush - 0.5) * 0.3) * if real > 500.0 { 0.85 } else { 0.45 } * (1.0 - dry * 0.9);
                    m.to(c::HILL_GRASS, yard);
                    soil = 0.8 * (1.0 - yard * 0.8);
                    dense = yard;
                    if far > 0.0 {
                        let lot = value_noise(x * 0.085, z * 0.085, 505);
                        m.to(if lot < 0.4 { c::ROOF } else if lot < 0.55 { c::TIN } else if lot < 0.64 { c::RUST } else { c::TOWN }, far * 0.7);
                        m.to(c::BROADLEAF, far * if middle > 0.62 { 0.5 } else { 0.1 });
                    }
                }
                Cover::Snow | Cover::Bare => {
                    m.0 = c::SCREE;
                    m.to(c::DARK_ROCK, 0.25 + broad * 0.3);
                    if dry > 0.0 {
                        // The cliffs of Spiti show their layers, tilted by the mountains.
                        let layer = value_noise((y + x * 0.11 - z * 0.05 + (middle - 0.5) * 9.0) * 0.085, broad * 3.0, 506);
                        m.to(if layer < 0.34 { c::UMBER } else if layer < 0.56 { c::OCHRE } else if layer < 0.78 { c::SANDSTONE } else { c::SLATE }, dry * 0.8);
                        // Fine dust gathers on the floors of dry valleys.
                        kinds[0] = dry * (1.0 - smoothstep(0.08, 0.3, steep)) * smoothstep(0.45, 0.7, middle) * 0.8;
                    }
                    stones = 0.75;
                }
                Cover::Wetland => {
                    m.0 = c::MARSH;
                    soil = 0.4;
                    grows = Growth::Weeds;
                    dense = 1.0;
                    kinds[3] = 1.0;
                }
                Cover::Moss => {
                    m.0 = c::LICHEN;
                    stones = 0.3;
                }
                Cover::Water => {
                    m.0 = c::SILT;
                    stones = 0.4;
                    soil = 0.3;
                    kinds = [0.3, 0.8, 0.0, 0.8];
                }
                Cover::None | Cover::Grass => {
                    m.0 = if real < 500.0 { c::PLAINS_GRASS } else { c::HILL_GRASS };
                    m.to(c::MEADOW, smoothstep(2300.0, 3200.0, real) * 0.8);
                    m.to(c::DRY_GRASS, ((1.0 - lush) * 0.55 + dry * 0.55 + smoothstep(3700.0, 4300.0, real) * 0.3).min(0.9));
                    stones = smoothstep(3500.0, 4300.0, real) * 0.45 + dry * 0.25;
                    dense = (0.4 + lush * 0.65) * (1.0 - dry * 0.85) * (1.0 - smoothstep(3900.0, 4500.0, real) * 0.7);
                }
            }

            // Cliffs, and faces that were cut or built for a road.
            let bare = if matches!(cover, Cover::Bare | Cover::Snow) { 0.3 } else { 0.0 };
            let ragged = (small - 0.5) * 0.28 + (middle - 0.5) * 0.3;
            let mut rock = smoothstep(0.78 - bare, 1.12 - bare, steep + ragged);
            // So far away that no deck is drawn, the painted road has to stand in for it.
            let gap = if lines && s.under_bridge(land, k) { FAR } else { f64::from(s.gap[k]) };
            if rock > 0.0 {
                // Beds of rock lie tilted and folded, and come out darker here and there.
                let bed = value_noise(y * 0.24 + x * 0.05 - z * 0.034 + (middle - 0.5) * 3.2 + (small - 0.5) * 0.7, broad * 9.0, 507);
                let darker = smoothstep(0.42, 0.72, bed) * smoothstep(0.2, 0.62, value_noise(x * 0.013 + 7.0, z * 0.013 + y * 0.02, 508));
                m.to(if dry > 0.4 { c::OCHRE } else { c::ROCK }, rock * 0.9);
                m.to(if dry > 0.4 { c::UMBER } else { c::DARK_ROCK }, rock * darker * 0.72);
                m.to(c::HILL_GRASS, rock * 0.24 * lush);
                // The walls between terraces are low, and mostly overgrown.
                let walls = f64::from(s.terraced[k]);
                if walls > 0.0 {
                    m.to(c::DRY_GRASS, walls * rock * 0.5);
                    m.to(c::HILL_GRASS, walls * rock * 0.45);
                    rock *= 1.0 - walls * 0.65;
                }
            }
            let aside = f64::from(s.aside[k]);
            // The road that is near, and its sample.
            let near = (gap < (0.5 * step).max(20.0) && s.road[k] >= 0).then(|| {
                let road = &land.roads[s.road[k] as usize];
                (road, js_round(f64::from(s.along[k]) / ROAD_STEP) as usize)
            });
            if gap < 14.0 && gap > 0.0 {
                if let Some((road, a)) = near {
                    let a = a.min(road.count - 1);
                    let kind = road.data.kind[a];
                    let beaten = (f64::from(road.lay[a]) * js_sign(aside)).max(0.0);
                    let verge = 1.0 - smoothstep(if kind as u8 <= RoadKind::FourLane as u8 { 2.0 } else { 1.3 }, 3.6 + small * 2.0, gap - beaten);
                    let made = smoothstep(0.7, 1.05, steep);
                    if made > 0.0 && road.data.built[a] == Built::Open {
                        // Stone walls hold the road up. Above it the hill is raw earth.
                        let wall = y < road.data.y[a] - 0.2;
                        m.to(if wall { c::MASONRY } else { c::CUT }, made * (1.0 - smoothstep(6.0, 14.0, gap)) * 0.8);
                        // Cuttings through a steep hill go down to its rock, and green things find a hold on it.
                        if !wall {
                            m.to(if dry > 0.5 { c::OCHRE } else { c::ROCK }, made * smoothstep(0.45, 0.9, natural + (middle - 0.5) * 0.5) * 0.75);
                            m.to(c::HILL_GRASS, made * smoothstep(0.5, 0.75, small * 0.55 + middle * 0.5 + lush * 0.12) * (1.0 - dry) * 0.7);
                        }
                        rock = rock.max(made * if wall { 0.9 } else { 0.6 });
                    }
                    m.to(if dry > 0.5 { c::SANDSTONE } else { c::VERGE }, verge * 0.75 * (1.0 - made));
                    stones = stones * (1.0 - verge) + verge * 0.7;
                    soil *= 1.0 - verge * 0.5;
                    litter *= 1.0 - verge;
                    kinds = kinds.map(|v| v * (1.0 - verge));
                    // Weeds thin out toward the traffic.
                    if gap < 4.0 && !matches!(grows, Growth::Grass | Growth::Weeds) {
                        grows = Growth::Weeds;
                    }
                    dense = dense.max((1.0 - dry) * 0.5) * (1.0 - verge * 0.92) * smoothstep(0.35, 1.2, gap);
                }
            }
            if gap <= 0.5 * step {
                if let Some((road, a)) = near {
                    // From afar the road is a line that covers part of each sample.
                    let a = a.min(road.count - 1);
                    let paved = f64::from(road.paved[a]);
                    let kind = road.data.kind[a];
                    let sealed = kind as u8 <= RoadKind::Hill as u8;
                    let share = ((0.5 * step - gap) / step).clamp(0.0, 1.0) * ((paved * 2.0) / step).min(1.0) * if road.data.built[a] == Built::Tunnel { 0.0 } else { 1.0 };
                    let colour = match (sealed, lines) {
                        (true, true) if dry > 0.5 => c::SANDSTONE,
                        (true, true) => c::VERGE,
                        (true, false) => c::TARMAC,
                        (false, _) => c::TRACK,
                    };
                    m.to(colour, share);
                    stones = stones * (1.0 - share) + share * 0.6;
                    soil = soil * (1.0 - share) + share * 0.4;
                    litter *= 1.0 - share;
                    rock *= 1.0 - share;
                    kinds = kinds.map(|v| v * (1.0 - share));
                    // Springs keep some hollows of a track soft, in the same places where wheels sink in.
                    if kind == RoadKind::Track && step <= 2.0 && road.data.built[a] == Built::Open {
                        kinds[3] = kinds[3].max(smoothstep(0.76, 0.82, value_noise(x * 0.03, z * 0.03, 411)) * share);
                        soil += (1.0 - soil) * kinds[3] * share;
                    }
                    dense = 0.0;
                    // Grass and shrubs grow between the carriageways.
                    let median = f64::from(road.median[a]);
                    let inside = median - aside.abs();
                    if inside > 0.3 && median > 0.9 {
                        let green = ((inside - 0.3) * 2.0).min(1.0) * (3.0 / step).min(1.0);
                        m.to(c::HILL_GRASS, green * 0.8);
                        stones *= 1.0 - green;
                        soil = soil * (1.0 - green) + green * 0.4;
                        grows = if small > 0.6 { Growth::Weeds } else { Growth::Grass };
                        dense = green;
                    }
                }
            }

            // Beds and shores.
            let (shore, bank) = (f64::from(s.shore[k]), f64::from(s.bank[k]));
            if shore < FAR && bank < 2.0 {
                let wet = 1.0 - smoothstep(-0.4, 2.0, bank);
                let sandy = value_noise(x * 0.05, z * 0.05, 412) > 0.62;
                m.to(if sandy { c::SAND } else { c::STONES }, wet * 0.85);
                stones = stones * (1.0 - wet) + wet * if sandy { 0.2 } else { 1.0 };
                rock *= 1.0 - wet;
                litter *= 1.0 - wet;
                soil = soil * (1.0 - wet) + wet * if sandy { 0.6 } else { 0.0 };
                dense *= 1.0 - wet;
                let left = if sandy { [1.0, 1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0, 0.0] };
                for (v, w) in kinds.iter_mut().zip(left) {
                    *v += (w - *v) * wet;
                }
            }
            let deep = f64::from(s.water[k]) - y;
            if deep > 0.0 {
                m.to(c::BED, (deep * 1.4).min(1.0));
            } else if deep > -1.2 {
                m.to(c::SILT, (1.0 + deep / 1.2) * 0.5);
            }

            // Broad changes of tone keep every scale interesting.
            let tone = 0.9 + broad * 0.14 + (middle - 0.5) * 0.12 + (small - 0.5) * 0.08 - hollow * 0.1;
            // Beside a road the snow lies as it does on the hill that the road was cut into.
            let drift = near.and_then(|(road, a)| road.drift.get(a)).map_or(0.0, |v| f64::from(*v));
            let walled = if drift > 0.0 { drift.min(1.0) * smoothstep(1.6, 2.6, gap) * (1.0 - smoothstep(8.0, 20.0, gap)) } else { 0.0 };
            if walled > 0.0 {
                rock *= 1.0 - walled;
                stones *= 1.0 - walled;
            }
            // As `snowiness` has it, from patterns that are at hand already.
            let lies = if gap < 14.0 { steep.max(natural) } else { steep } * (1.0 - walled);
            let patchy = (p.snow[0].out[i] - 0.5) * 520.0 + (p.snow[1].out[i] - 0.5) * 260.0;
            let snowy = real + patchy + north * 420.0 - smoothstep(0.95, 1.5, lies) * 1600.0 - dry * 1450.0
                - (1.0 - smoothstep(3.0, 14.0, gap)) * 260.0 * (1.0 - walled)
                + walled * 900.0;
            let paint = m.0.map(|v| byte((v * tone).clamp(0.0, 255.0)));
            out.colour.push([paint[0], paint[1], paint[2], byte((((snowy - SNOW_FROM) / (SNOW_TO - SNOW_FROM)) * 255.0).clamp(0.0, 255.0))]);
            let rest = 1.0 - rock;
            let share = |v: f64| byte(v.min(1.0) * rest * 255.0);
            out.ground.push([byte(rock * 255.0), share(stones), share(soil), share(litter)]);
            out.kinds.push(kinds.map(|v| byte(v.clamp(0.0, 1.0) * 255.0 + 0.5)));
            if let Some(growth) = &mut growth {
                dense *= (1.0 - rock * 0.75) * (1.0 - smoothstep(2900.0, 3200.0, snowy));
                growth.push(if deep > -0.06 || dense < 0.02 { 0 } else { grows as u8 * 32 + js_round(dense.min(1.0) * 31.0) as u8 });
            }
        }
    }
    out.growth = growth;
}
