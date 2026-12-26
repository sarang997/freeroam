//! Houses along the roads and in the towns.
use super::climate::{dryness_at, REAL_HEIGHT};
use super::land::{with_pieces, Cover, Land};
use super::pack::{RoadKind, ROAD_STEP};
use super::roads::{line_of, sample_of, Beside};
use super::sites::sites_of;
use crate::noise::{hash2, js_round, value_noise};

/// How a house is built. It follows from where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HomeStyle {
    /// Plastered concrete with a flat roof, in every colour.
    Concrete = 0,
    /// Bare brick with a flat roof, in the villages of the plains.
    Brick = 1,
    /// Concrete below and a bright tin roof above, all over the hills.
    Tin = 2,
    /// Stone laced with beams, a timber upper floor and a slate roof, in the old villages of Kullu.
    Timber = 3,
    /// Whitewashed mud brick with dark windows and firewood on the roof, in Spiti and Lahaul.
    Mud = 4,
    /// Blocks of flats around the cities.
    Tower = 5,
}
pub type HomeStyleId = HomeStyle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Home {
    /// Middle of the building, at the level of its ground floor.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unit direction that its front faces.
    pub hx: f64,
    pub hz: f64,
    pub wide: f64,
    pub deep: f64,
    /// Storeys from the ground floor up.
    pub floors: u32,
    /// Metres that its walls reach below the ground floor, down a slope.
    pub foot: f64,
    pub style: HomeStyle,
    /// Shops on the ground floor.
    pub shop: bool,
    /// Whole number that everything else about it follows from.
    pub seed: i32,
}

pub const STOREY: f64 = 3.1;
/// Metres of road in front of each building of a row.
const PLOT: f64 = 9.6;

/// Buildings behind the rows stand in a loose grid of this many metres.
const YARD: f64 = 12.8;
/// Metres back from the road that a row and its yards take up.
const ROW: f64 = 12.0;

/// Lowest and highest natural ground under the corners of a building.
fn footing(land: &Land, x: f64, z: f64, hx: f64, hz: f64, wide: f64, deep: f64) -> (f64, f64) {
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), (a, b)| {
        let (u, v) = ((a * wide) / 2.0, (b * deep) / 2.0);
        let h = land.smooth_at(x + hz * u + hx * v, z - hx * u + hz * v);
        (low.min(h), high.max(h))
    })
}

fn style_at(x: f64, z: f64, real: f64, seed: i32) -> HomeStyle {
    let r = hash2(seed, 1, 701);
    if dryness_at(x, z) > 0.35 {
        return if r < 0.9 { HomeStyle::Mud } else { HomeStyle::Tin };
    }
    if real < 480.0 {
        let brick = if value_noise(x * 0.004, z * 0.004, 702) > 0.5 { 0.5 } else { 0.12 };
        return if r < brick { HomeStyle::Brick } else { HomeStyle::Concrete };
    }
    if real < 1150.0 {
        return if r < 0.3 { HomeStyle::Tin } else { HomeStyle::Concrete };
    }
    // Old villages keep to stone and timber around Kullu and Manali, and up the side valleys.
    let old = if z < -11000.0 && z > -22500.0 && x > -3500.0 && x < 6500.0 {
        0.42
    } else if z < -5000.0 && x > 1500.0 && x < 6000.0 {
        0.4
    } else {
        0.1
    };
    if r < old {
        HomeStyle::Timber
    } else if r < old + (1.0 - old) * 0.72 {
        HomeStyle::Tin
    } else {
        HomeStyle::Concrete
    }
}

/// Whether a stretch of road runs through houses: on the satellite map, or around a place that people live in.
fn bustle(land: &Land, x: f64, z: f64) -> f64 {
    (land.settled(x, z) * 1.6 + 0.35).max(if land.cover_at(x, z) == Cover::Built { 0.75 } else { 0.0 })
}

/// The building beside a road at a numbered plot, or None where there is none. `side` is 1 for the left of someone going
/// toward higher samples and -1 for the right.
pub fn row_home(land: &Land, road: usize, plot: i32, side: i32) -> Option<Home> {
    let r = &land.roads[road];
    let seed = road as i32 * 40000 + plot * 2 + i32::from(side == 1);
    let i = sample_at(plot);
    if !r.open(i - 3, i + 3) {
        return None;
    }
    let i = i as usize;
    let kind = r.kind[i];
    if kind >= RoadKind::Track || f64::from(r.drift[i]) > 0.4 {
        return None;
    }
    // Lay-bys stay open.
    let way = f64::from(side);
    if r.lay[i - 2..=i + 2].iter().any(|&lay| lay * side as f32 > 0.0) {
        return None;
    }
    let (hx, hz) = (f64::from(r.hx[i]), f64::from(r.hz[i]));
    let level = f64::from(r.level[i]);
    let out = level + 5.0;
    let busy = bustle(land, r.x[i] + hz * way * out, r.z[i] - hx * way * out);
    if busy <= 0.0 || hash2(seed, 0, 703) > busy * if kind.divided() { 0.75 } else { 0.92 } {
        return None;
    }
    // Tight bends leave no room for a straight front.
    if f64::from(r.bend[i]).abs() > 0.03 {
        return None;
    }
    let real = r.y[i] * REAL_HEIGHT;
    // Houses stand at samples of the road, some of them only two samples from the next one.
    let wide = (6.6 + hash2(seed, 2, 703) * 2.7).min(if land.organic { 2.0 * ROAD_STEP } else { f64::INFINITY });
    let deep = 6.4 + hash2(seed, 3, 703) * 3.6;
    // Wide roads have a service lane beside them.
    let lane = match kind {
        RoadKind::Expressway => 6.5,
        RoadKind::FourLane => 3.5,
        _ => -0.15,
    };
    let front = level + lane + hash2(seed, 4, 703) * 0.5;
    let aside = way * (front + deep / 2.0);
    let (x, z) = (r.x[i] + hz * aside, r.z[i] - hx * aside);
    let fall = r.fall(side)[i];
    if !(-6.5..=11.0).contains(&fall) {
        return None;
    }
    // Room for the mouths of other roads, and for the river.
    if [-0.5, 0.0, 0.5].into_iter().any(|u| crowded(land, x + hx * u * wide, z + hz * u * wide, road, i, deep / 2.0 + 1.0)) {
        return None;
    }
    if land.river_gap(x, z, 12.0) < deep / 2.0 + 1.0 || sites_of(land).taken(x, z, 3.0) {
        return None;
    }
    let (fx, fz) = (-hz * way, hx * way);
    let (low, _) = footing(land, x, z, fx, fz, wide, deep);
    let y = r.y[i] + 0.12;
    let style = style_at(x, z, real, seed);
    let tall = hash2(seed, 5, 703);
    let floors = match style {
        HomeStyle::Mud => if tall < 0.45 { 1 } else { 2 },
        HomeStyle::Timber => 2 + u32::from(tall > 0.8),
        _ => 1 + (tall * if busy > 0.9 { 3.4 } else { 2.6 }) as u32,
    };
    let shop = hash2(seed, 6, 703) < 0.35 + busy * 0.45 && style != HomeStyle::Timber;
    Some(Home { x, y, z, hx: fx, hz: fz, wide, deep, floors, foot: (y - low + 0.5).max(0.6), style, shop, seed })
}

/// Whether another road runs through here, or an earlier or later part of the same one.
fn crowded(land: &Land, x: f64, z: f64, road: usize, sample: usize, room: f64) -> bool {
    with_pieces(|pieces| {
        land.road_index.within(x - 34.0, z - 34.0, x + 34.0, z + 34.0, pieces);
        pieces.iter().any(|&piece| {
            let (l, i) = (line_of(piece), sample_of(piece));
            if l == road && i.abs_diff(sample) < 9 {
                return false;
            }
            let r = &land.roads[l];
            let reach = f64::from(r.level[i]) + room;
            Beside::of(&r.x, &r.z, i, x, z).squared() < reach * reach
        })
    })
}

/// The sample of a road that the building on a plot stands at.
#[inline]
fn sample_at(plot: i32) -> i64 {
    js_round(((f64::from(plot) + 0.5) * PLOT) / ROAD_STEP) as i64
}

/// Distance along a road to the middle of the widest gap between plots near a sample.
pub(super) fn gap_near(sample: usize) -> f64 {
    let here = plot_at(sample);
    let gaps = (here - 1..=here + 1).map(|p| (sample_at(p), sample_at(p + 1)));
    let away = |&(a, b): &(i64, i64)| (a + b - 2 * sample as i64).abs();
    let (a, b) = gaps.min_by_key(|g| (g.0 - g.1, away(g))).unwrap_or_default();
    (a + b) as f64 / 2.0 * ROAD_STEP
}

/// The plot that a road sample belongs to.
#[inline]
pub fn plot_at(sample: usize) -> i32 {
    ((sample as f64 * ROAD_STEP) / PLOT).floor() as i32
}

/// Moves a yard toward the middle of its cluster of three by three, which leaves lanes between clusters, and bends the
/// rows like the hill that they follow.
fn gathered(i: i32, j: i32, x: f64, z: f64) -> (f64, f64) {
    let middle = |k: i32| (f64::from(k.div_euclid(3)) * 3.0 + 1.5) * YARD;
    let (a, b) = (i.div_euclid(3), j.div_euclid(3));
    let tight = 0.8 + hash2(a, b, 723) * 0.12;
    let (cx, cz) = (middle(i), middle(j));
    // A whole cluster turns and shifts as one, so that its houses never meet.
    let (sn, cs) = ((hash2(a, b, 724) - 0.5) * 0.5).sin_cos();
    let (u, v) = ((x - cx) * tight, (z - cz) * tight);
    let (mx, mz) = cluster(i, j);
    (mx + u * cs - v * sn, mz + u * sn + v * cs)
}

/// The seed of the building in a yard, from which `yard_of` finds the yard again.
fn yard_seed(i: i32, j: i32) -> i32 {
    1_000_000_000 + ((i + 8192) % 16384) * 16384 + ((j + 8192) % 16384)
}

pub(super) fn yard_of(seed: i32) -> (i32, i32) {
    let code = seed - 1_000_000_000;
    (code / 16384 - 8192, code % 16384 - 8192)
}

/// The middle of the cluster that a yard belongs to.
pub(super) fn cluster(i: i32, j: i32) -> (f64, f64) {
    let middle = |k: i32| (f64::from(k.div_euclid(3)) * 3.0 + 1.5) * YARD;
    let (cx, cz) = (middle(i), middle(j));
    let bend = |salt: i32| (value_noise(cx * 0.013, cz * 0.013, salt) - 0.5) * 7.0;
    (cx + bend(725), cz + bend(726))
}

/// One building away from the roads, or None. `i` and `j` count yards from the corner of the world.
fn yard_home(land: &Land, i: i32, j: i32) -> Option<Home> {
    let (mut x, mut z) = ((f64::from(i) + 0.5 + (hash2(i, j, 711) - 0.5) * 0.22) * YARD, (f64::from(j) + 0.5 + (hash2(i, j, 712) - 0.5) * 0.22) * YARD);
    if land.organic {
        (x, z) = gathered(i, j, x, z);
    }
    let town = land.settled(x, z);
    let cover = land.cover_at(x, z);
    let luck = hash2(i, j, 713);
    let built = if cover == Cover::Built {
        0.8
    } else if town > 0.0 {
        0.32 + town * 0.62
    } else {
        0.0
    };
    // Some clusters keep a yard in their middle, and whole gaps are left for a field or a few trees.
    if land.organic && built > 0.0 {
        let (a, b) = (i.div_euclid(3), j.div_euclid(3));
        if (i.rem_euclid(3), j.rem_euclid(3)) == (1, 1) && hash2(a, b, 721) < 0.62 - town.max(0.0) * 0.5 || hash2(a, b, 722) < 0.12 - town.max(0.0) * 0.14 {
            return None;
        }
    }
    let hamlet = land.hamlet(x, z);
    let built = if hamlet > 0.0 { 0.96 } else { built };
    // Farmhouses stand among their fields.
    let farm = if built > 0.0 {
        0.0
    } else if town > -1.0 && cover != Cover::Water {
        0.05 * (1.4 + town)
    } else if cover == Cover::Crops {
        0.0035
    } else {
        0.0
    };
    if luck > built.max(farm) {
        return None;
    }
    let flat = 6.0;
    let gx = (land.smooth_at(x + flat, z) - land.smooth_at(x - flat, z)) / (2.0 * flat);
    let gz = (land.smooth_at(x, z + flat) - land.smooth_at(x, z - flat)) / (2.0 * flat);
    let slope = (gx * gx + gz * gz).sqrt();
    if slope > if hamlet > 0.0 { 1.0 } else { 0.75 } || land.lake_at(x, z) > -1e6 || land.river_gap(x, z, 14.0) < 7.5 {
        return None;
    }
    let y0 = land.smooth_at(x, z);
    let real = y0 * REAL_HEIGHT;
    // Whole blocks of the cities are flats.
    let block = hash2(i.div_euclid(8), j.div_euclid(8), 714);
    let tower = built > 0.7 && real < 420.0 && block < 0.13 && slope < 0.05;
    if tower && ((i & 1) != 0 || (j & 1) != 0) {
        return None;
    }
    let (wide, deep) = if tower { (15.0 + hash2(i, j, 715) * 5.0, 13.0 + hash2(i, j, 716) * 4.0) } else { (6.0 + hash2(i, j, 715) * 3.4, 6.0 + hash2(i, j, 716) * 3.4) };
    // Neighbours in a cluster nearly touch.
    let (wide, deep) = if land.organic && !tower && built > 0.0 { (5.8 + hash2(i, j, 715) * 2.6, 5.6 + hash2(i, j, 716) * 2.6) } else { (wide, deep) };
    if land.road_gap(x, z, 40.0) < if built > 0.0 { ROW } else { 3.0 } + deep / 2.0 || sites_of(land).taken(x, z, deep / 2.0 + 1.0) {
        return None;
    }
    // Houses look down the hill. On the plains they line up along lanes.
    let (hx, hz) = if slope > 0.09 {
        (-gx / slope, -gz / slope)
    } else {
        let turn = hash2(i.div_euclid(6), j.div_euclid(6), 717) * 0.9;
        let l = (1.0 + turn * turn).sqrt();
        let (c, s) = (1.0 / l, turn / l);
        [(c, s), (-s, c), (-c, -s), (s, -c)][(hash2(i, j, 718) * 4.0) as usize]
    };
    let (low, high) = footing(land, x, z, hx, hz, wide, deep);
    let y = y0 + ((high - y0) * 0.45).min(1.1) + 0.2;
    let tall = hash2(i, j, 719);
    let seed = yard_seed(i, j);
    let style = if tower { HomeStyle::Tower } else if hamlet <= 0.0 { style_at(x, z, real, seed) } else if hash2(seed, 1, 701) < 0.8 { HomeStyle::Timber } else { HomeStyle::Tin };
    let floors = match style {
        HomeStyle::Tower => 8 + (tall * 7.0) as u32,
        HomeStyle::Mud => 1 + u32::from(tall > 0.4),
        HomeStyle::Timber => 2 + u32::from(tall > 0.7),
        _ => 1 + (tall * if built > 0.6 { 3.3 } else { 2.0 }) as u32,
    };
    let foot = (y - low + 0.5).max(0.6);
    // Nobody builds a wall of two storeys to put a house on. Where the hill falls away the house reaches down it, so
    // that its lower storeys count among its floors.
    let floors = if land.organic && !tower {
        if foot > 6.8 {
            return None;
        }
        let sunk = ((foot - 0.9) / STOREY).max(0.0) as u32;
        floors.saturating_sub(sunk).max(if style == HomeStyle::Timber && sunk < 2 { 2 } else { 1 })
    } else {
        floors
    };
    Some(Home { x, y, z, hx, hz, wide, deep, floors, foot, style, shop: false, seed })
}

/// Every building whose middle lies in a square of the world. Squares are whole tiles, 64 m a side. They are added to `out`.
pub fn homes_on(land: &Land, x0: f64, z0: f64, side: f64, out: &mut Vec<Home>) {
    let inside = |h: &Home| h.x >= x0 && h.x < x0 + side && h.z >= z0 && h.z < z0 + side;
    // A building stands up to 30 m from its road.
    with_pieces(|pieces| {
        land.road_index.within(x0 - 32.0, z0 - 32.0, x0 + side + 32.0, z0 + side + 32.0, pieces);
        let mut last = None;
        for &piece in &*pieces {
            let at = (line_of(piece), plot_at(sample_of(piece)));
            if last == Some(at) {
                continue;
            }
            last = Some(at);
            out.extend([1, -1].into_iter().filter_map(|way| row_home(land, at.0, at.1, way)).filter(inside));
        }
    });
    // Clusters lean out of their squares by a yard at most.
    let slack = if land.organic { 1.2 } else { 0.2 };
    let yards = |from: f64| (from / YARD - slack).floor() as i32..=((from + side) / YARD + slack).floor() as i32;
    for j in yards(z0) {
        out.extend(yards(x0).filter_map(|i| yard_home(land, i, j)).filter(inside));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yards_are_found_again_near_their_clusters() {
        let land = Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap().enliven();
        let mut homes = Vec::new();
        // Around Manali.
        homes_on(&land, -512., -19520., 512., &mut homes);
        let yards: Vec<_> = homes.iter().filter(|h| h.seed >= 1_000_000_000).collect();
        assert!(yards.len() > 50, "{}", yards.len());
        for h in &yards {
            let (i, j) = yard_of(h.seed);
            assert_eq!(yard_seed(i, j), h.seed);
            let (x, z) = cluster(i, j);
            assert!((x - h.x).hypot(z - h.z) < YARD * 2.5, "{i} {j}: {x} {z} is far from {} {}", h.x, h.z);
        }
        let ways: usize = yards.iter().map(|h| crate::himachal::Building::new(&land, h).surroundings(&land).ways.len()).sum();
        println!("{} houses, {ways} ways", yards.len());
        assert!(ways > yards.len() / 3);
    }
}
