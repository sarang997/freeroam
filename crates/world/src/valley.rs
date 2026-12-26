//! The valley: a camp, a trail to a lookout, a muddy shortcut, a creek and a highway with a village.
use std::sync::Arc;

use crate::highway::{highway_solids, lay_highway, Highway};
use crate::noise::{hash2, js_round, lerp, smoothstep, value_noise};
use crate::roadside::{lay_roadside, levelled, roadside_solids, terraces, ModelName, Placement, Terrace};
use crate::surfaces::Surface;
use crate::terrain::Grid;
use crate::trail::{distance, heading_at, lay_trail, limit_climb, nearest_sample, smooth, Trail};
use crate::types::{BarrelProp, BoxProp, Checkpoint, GameMap, GroundLookup, Lookup, RockProp, SpawnPad, StaticProp, TreeProp, Vec3};

const SIZE: usize = 1024;
const HALF: f64 = 512.0;
const N: usize = SIZE + 1;
const SEED: i32 = 2718;

/// Edge length of a terrain tile in metres.
pub const CHUNK_SIZE: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValleyPlace {
    pub x: f64,
    pub z: f64,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tower {
    pub x: f64,
    pub z: f64,
    pub half_base: f64,
}

/// Named places in the valley. North is +Z, uphill from camp to the lookout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValleyPlaces {
    pub camp: ValleyPlace,
    pub lookout: ValleyPlace,
    /// Fire lookout. The last bend of the road circles it.
    pub tower: Tower,
}

pub const VALLEY: ValleyPlaces = ValleyPlaces {
    camp: ValleyPlace { x: 60.0, z: -408.0, radius: 30.0 },
    lookout: ValleyPlace { x: -112.0, z: 424.0, radius: 19.0 },
    tower: Tower { x: -127.0, z: 401.0, half_base: 3.1 },
};

/// Half the width of the main road, which leaves room to drive side by side.
const ROAD: f64 = 3.7;
const SHORTCUT: f64 = 2.9;

#[rustfmt::skip]
const MAIN_ROUTE: [[f64; 2]; 54] = [
    [60.0, -424.0], [60.0, -396.0], [52.0, -366.0], [24.0, -336.0], [-22.0, -318.0], [-58.0, -292.0], [-62.0, -258.0], [-34.0, -234.0], [-10.0, -214.0], [-2.0, -190.0],
    [2.0, -166.0], [4.0, -140.0], [12.0, -116.0], [48.0, -96.0], [106.0, -84.0], [160.0, -62.0], [214.0, -54.0], [262.0, -34.0], [296.0, -8.0], [300.0, 20.0], [276.0, 42.0],
    [226.0, 48.0], [168.0, 44.0], [112.0, 62.0], [52.0, 78.0], [-8.0, 74.0], [-68.0, 86.0], [-128.0, 108.0], [-182.0, 112.0], [-222.0, 128.0], [-238.0, 156.0], [-218.0, 180.0],
    [-168.0, 184.0], [-112.0, 196.0], [-54.0, 190.0], [4.0, 204.0], [66.0, 222.0], [128.0, 220.0], [186.0, 236.0], [236.0, 258.0], [252.0, 288.0], [226.0, 316.0],
    [176.0, 324.0], [122.0, 340.0], [66.0, 336.0], [10.0, 348.0], [-44.0, 342.0], [-98.0, 350.0], [-146.0, 362.0], [-176.0, 386.0], [-170.0, 416.0], [-136.0, 432.0], [-102.0, 428.0], [-86.0, 404.0],
];

#[rustfmt::skip]
const SHORTCUT_ROUTE: [[f64; 2]; 15] = [
    [8.0, -126.0], [-24.0, -108.0], [-72.0, -104.0], [-118.0, -86.0], [-170.0, -84.0], [-222.0, -66.0], [-266.0, -36.0], [-284.0, 2.0], [-262.0, 34.0], [-216.0, 40.0],
    [-176.0, 52.0], [-180.0, 78.0], [-216.0, 92.0], [-240.0, 112.0], [-240.0, 142.0],
];

/// Creek course and water level at intervals of 64 m, flowing from +X to -X.
const CREEK_Z: [f64; 17] =
    [-268.0, -262.0, -244.0, -230.0, -236.0, -222.0, -206.0, -196.0, -198.0, -190.0, -176.0, -182.0, -204.0, -214.0, -200.0, -206.0, -216.0];
const CREEK_DEPTH: f64 = 0.95;
const FORD_DEPTH: f64 = 0.36;

pub const TRAIL_REACH: f64 = 26.0;
/// Place of the highway in the list of roads to carve, after the two trails.
const PAVED: i32 = 2;
/// Samples of one road never reach this number, so an owner holds both the road and the sample.
const ROADS_APART: i32 = 100_000;

/// Course of the creek, indexed by whole metres from the -X edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Creek {
    pub z: Vec<f64>,
    pub level: Vec<f64>,
    pub half: Vec<f64>,
}

/// What the ground of the valley is made of, one entry per whole metre: `[iz * 1025 + ix]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ValleyGround {
    /// `Surface as u8`, without the water.
    pub surfaces: Vec<u8>,
    /// Metres to the middle of the nearest road, up to [`TRAIL_REACH`].
    pub trail_distance: Vec<f32>,
    pub creek: Creek,
}

/// The map, and the tables behind it that a renderer wants too.
#[derive(Clone)]
pub struct Valley {
    pub map: Arc<GameMap>,
    pub ground: Arc<ValleyGround>,
}

#[inline]
fn index(ix: usize, iz: usize) -> usize {
    iz * N + ix
}

/// The whole metre next to a coordinate, counted from the edge.
#[inline]
fn metre(v: f64) -> usize {
    js_round(v + HALF).clamp(0.0, SIZE as f64) as usize
}

fn lay_creek() -> Creek {
    let mut z: Vec<f64> = (0..N)
        .map(|i| {
            let t = i as f64 / 64.0;
            let k = (i / 64).min(CREEK_Z.len() - 2);
            let f = t - k as f64;
            lerp(CREEK_Z[k], CREEK_Z[k + 1], f * f * (3.0 - 2.0 * f)) + (value_noise(i as f64 / 19.0, 4.0, SEED + 50) - 0.5) * 7.0
        })
        .collect();
    smooth(&mut z, 9, 2);
    let level = (0..N).map(|i| 10.2 + (i as f64 - HALF) * 0.0085).collect();
    let half = (0..N).map(|i| 3.9 + value_noise(i as f64 / 26.0, 9.0, SEED + 51) * 2.6).collect();
    Creek { z, level, half }
}

/// Value noise on a turned lattice, so that its grain does not line up with the map.
#[inline]
fn folds(x: f64, z: f64, scale: f64, seed: i32) -> f64 {
    value_noise((0.8 * x + 0.6 * z) / scale + 31.7, (0.8 * z - 0.6 * x) / scale + 11.3, seed)
}

/// The land before water and roads shape it. Defined beyond the map too, for the view from the ridge.
pub fn wild(x: f64, z: f64) -> f64 {
    let warp = (value_noise(x / 150.0, z / 150.0, SEED + 1) - 0.5) * 64.0;
    let t = ((z + warp + 92.0) / 440.0).clamp(0.0, 1.0);
    let slope = 0.68 * t + 0.32 * t * t * (3.0 - 2.0 * t);
    let on_mountain = smoothstep(0.0, 0.16, t);
    let mut h = 13.0 + 142.0 * slope + x * 0.0085 * (1.0 - on_mountain);

    // Shoulders, gullies and smaller folds, which grow with the mountain.
    let vigour = lerp(0.24, 1.0, on_mountain);
    let bend_x = x + (folds(x, z, 41.0, SEED + 30) - 0.5) * 34.0 + (folds(x, z, 13.0, SEED + 31) - 0.5) * 9.0;
    let bend_z = z + (folds(x, z, 41.0, SEED + 32) - 0.5) * 34.0 + (folds(x, z, 13.0, SEED + 33) - 0.5) * 9.0;
    h += (folds(bend_x, bend_z, 104.0, SEED + 2) - 0.5) * 31.0 * vigour;
    h += (folds(bend_x, bend_z, 43.0, SEED + 3) - 0.5) * 11.0 * vigour;
    h += (folds(x, z, 13.0, SEED + 4) - 0.5) * 2.2 * vigour;
    // Crags break through where the mountain is steepest.
    let crag = smoothstep(0.62, 0.71, folds(bend_x, bend_z, 62.0, SEED + 5) * 0.86 + folds(x, z, 8.0, SEED + 6) * 0.14);
    h += crag * on_mountain * (1.0 - smoothstep(0.82, 1.0, t)) * (6.0 + folds(x, z, 11.0, SEED + 34) * 5.0);

    // The saddle dips between two summits, and the ground falls away behind the ridge.
    let saddle = distance(x, z, 214.0, 312.0);
    h -= 13.0 * (1.0 - smoothstep(20.0, 110.0, saddle));
    h += 30.0 * (1.0 - smoothstep(20.0, 150.0, distance(x, z, 330.0, 400.0)));
    h += 20.0 * (1.0 - smoothstep(10.0, 95.0, distance(x, z, VALLEY.lookout.x, VALLEY.lookout.z)));
    h -= smoothstep(456.0, 620.0, z) * 58.0;

    // Valley walls keep everyone in without looking like a fence.
    let side = smoothstep(318.0, 540.0, x.abs() + (folds(x, z, 90.0, SEED + 7) - 0.5) * 120.0);
    h += side * (96.0 + folds(bend_x, bend_z, 70.0, SEED + 8) * 60.0) * (1.0 - slope * 0.55);
    h += smoothstep(432.0, 560.0, -z + (folds(x, z, 60.0, SEED + 9) - 0.5) * 60.0) * (74.0 + folds(bend_x, bend_z, 64.0, SEED + 10) * 40.0);
    // Higher country beyond the edge of the map.
    let beyond = smoothstep(560.0, 1500.0, distance(x, z, 0.0, 0.0) * 0.55 + x.abs().max(z.abs()) * 0.45);
    h += beyond * (120.0 + folds(bend_x, bend_z, 260.0, SEED + 11) * 330.0 + folds(bend_x, bend_z, 95.0, SEED + 12) * 80.0);
    h
}

/// Works through the rows of a square table on all processors. `work` gets a row's number and its entries.
fn by_rows<T: Send>(table: &mut [T], work: impl Fn(usize, &mut [T]) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let rows = N.div_ceil(threads);
    std::thread::scope(|scope| {
        for (k, part) in table.chunks_mut(rows * N).enumerate() {
            let work = &work;
            scope.spawn(move || {
                for (i, row) in part.chunks_mut(N).enumerate() {
                    work(k * rows + i, row);
                }
            });
        }
    });
}

/// Length along the shortcut of each pocket of deep mud, as a share of the whole.
const BOGS: [f64; 3] = [0.2, 0.45, 0.72];
const BOG_HALF_LENGTH: f64 = 6.5;

/// Builds the valley. The result is the same on every machine, and the same as in the browser.
pub fn create_valley() -> Valley {
    let mut heights = vec![0.0_f32; N * N];
    by_rows(&mut heights, |iz, row| {
        for (ix, h) in row.iter_mut().enumerate() {
            *h = wild(ix as f64 - HALF, iz as f64 - HALF) as f32;
        }
    });
    let ValleyPlaces { camp, lookout, .. } = VALLEY;

    let mut main = lay_trail("switchbacks", &MAIN_ROUTE, ROAD, 1.0);
    let mut shortcut = lay_trail("shortcut", &SHORTCUT_ROUTE, SHORTCUT, 1.0);
    let creek = lay_creek();

    // Roads follow the land, evened out so that no pitch is abrupt.
    let land = Grid { size: SIZE as f64, cell_size: 1.0, cells: SIZE, heights: &heights };
    let camp_height = land.height_at(camp.x, camp.z);
    for trail in [&mut main, &mut shortcut] {
        for i in 0..trail.count {
            trail.y[i] = land.height_at(trail.x[i], trail.z[i]);
        }
        smooth(&mut trail.y, 24, 3);
    }
    limit_climb(&mut main.y, |_| 0.145);
    smooth(&mut main.y, 6, 2);
    let summit = main.y[main.count - 30];
    let mut ford = 0;
    let mut nearest = f64::INFINITY;
    for i in 0..main.count {
        let gap = (main.z[i] - creek.z[metre(main.x[i])]).abs();
        if gap < nearest {
            nearest = gap;
            ford = i;
        }
    }
    let ford_level = creek.level[metre(main.x[ford])] - FORD_DEPTH;
    for i in 0..main.count {
        let s = i as f64;
        let from_ford = i.abs_diff(ford) as f64;
        main.y[i] = lerp(camp_height, main.y[i], smoothstep(30.0, 85.0, s));
        main.y[i] = lerp(ford_level, main.y[i], smoothstep(5.0, 34.0, from_ford));
        main.y[i] = lerp(main.y[i], summit, smoothstep(main.count as f64 - 72.0, main.count as f64 - 46.0, s));
        // Passing bays every couple of hundred metres.
        let bay = ((i % 230) as f64 - 115.0).abs();
        main.half[i] = ROAD + 2.0 * (1.0 - smoothstep(9.0, 19.0, bay)) * smoothstep(60.0, 90.0, s) * (1.0 - smoothstep(18.0, 40.0, 40.0 - from_ford.min(40.0)));
    }
    let end = shortcut.count - 1;
    shortcut.y[0] = main.y[nearest_sample(&main, shortcut.x[0], shortcut.z[0])];
    shortcut.y[end] = main.y[nearest_sample(&main, shortcut.x[end], shortcut.z[end])];
    let bogs = BOGS.map(|f| js_round(f * shortcut.count as f64));
    // Mud collects where the ground is level, with steeper pitches between.
    let from_bogs = |i: usize| bogs.iter().map(|b| (i as f64 - b).abs()).fold(f64::INFINITY, f64::min);
    limit_climb(&mut shortcut.y, |i| lerp(0.02, 0.2, smoothstep(8.0, 20.0, from_bogs(i))));
    smooth(&mut shortcut.y, 4, 2);
    for i in 0..shortcut.count {
        // Firm ground beside each bog, wide enough to stand and tow from.
        shortcut.half[i] = SHORTCUT + 1.9 * (1.0 - smoothstep(5.0, 13.0, (from_bogs(i) - 17.0).abs()));
    }

    let highway = lay_highway(&main, |x| creek.level[metre(x)]);
    // Level ground for the village.
    let yards = terraces(&highway);

    by_rows(&mut heights, |iz, row| {
        let z = iz as f64 - HALF;
        for (ix, h) in row.iter_mut().enumerate() {
            let x = ix as f64 - HALF;
            // The creek cuts its bed, with banks that widen where the land is high.
            let level = creek.level[ix];
            let before = creek.z[ix.saturating_sub(3)];
            let after = creek.z[(ix + 3).min(SIZE)];
            let tilt = 6.0 / (36.0 + (after - before) * (after - before)).sqrt();
            let d = (z - creek.z[ix]).abs() * tilt;
            // Nothing lies below the creek, or it would be under water.
            let land = f64::from(*h).max(level + 0.7);
            let half = creek.half[ix];
            let bank = 8.0 + (land - level - 2.5).max(0.0) * 1.25;
            let bed = level - CREEK_DEPTH * (1.0 - 0.45 * smoothstep(0.0, half, d)) + (value_noise(x / 3.0, z / 3.0, SEED + 52) - 0.5) * 0.36;
            *h = lerp(bed, land, smoothstep(half * 0.8, half + bank, d)) as f32;

            // Level ground for camp and the lookout.
            let d = distance(x, z, camp.x, camp.z);
            if d < 74.0 {
                *h = lerp(camp_height, f64::from(*h), smoothstep(camp.radius, 74.0, d)) as f32;
            }
            let e = distance(x, z, lookout.x, lookout.z);
            if e < 46.0 {
                *h = lerp(summit, f64::from(*h), smoothstep(lookout.radius, 46.0, e)) as f32;
            }
            for yard in &yards {
                if (x - yard.x).abs() < yard.radius + 9.0 && (z - yard.z).abs() < yard.radius + 9.0 {
                    *h = levelled(yard, x, z, f64::from(*h)) as f32;
                }
            }
        }
    });

    let cut = cut_roads(&main, &shortcut, &highway);
    by_rows(&mut heights, |iz, row| {
        let z = iz as f64 - HALF;
        for (ix, h) in row.iter_mut().enumerate() {
            let c = &cut[index(ix, iz)];
            if c.weight == 0.0 {
                continue;
            }
            let x = ix as f64 - HALF;
            let road = f64::from(c.height) / f64::from(c.weight);
            let land = f64::from(*h);
            let paved = c.road() == PAVED;
            let reach = f64::from(c.reach);
            // A mountain road is blasted from the rock, so its sides are steeper than a track's.
            let shoulder = (TRAIL_REACH - 6.0).min(if paved { 2.4 + (land - road).abs() * 0.8 } else { 3.5 + (land - road).abs() * 1.7 });
            let muddy = c.road() == 1;
            let rough = (value_noise(x / 2.7, z / 2.7, SEED + 20) - 0.5) * if muddy { 0.2 } else { 0.09 } + (value_noise(x / 9.0, z / 9.0, SEED + 21) - 0.5) * 0.16;
            let in_camp = 1.0 - smoothstep(camp.radius - 4.0, camp.radius + 8.0, distance(x, z, camp.x, camp.z));
            let even = if paved { smoothstep(-0.4, 1.6, reach) } else { 1.0 - in_camp };
            *h = lerp(road + rough * even, land, smoothstep(if paved { 0.9 } else { 0.4 }, shoulder, reach)) as f32;
        }
    });

    // The banks fall away under the bridge, clear of its beams.
    let [near, far] = highway.bridge.map(|i| metre(highway.road.z[i]));
    let (middle, deck) = (metre(highway.road.x[highway.bridge[0]]), highway.road.y[highway.bridge[0]]);
    for iz in near + 1..far {
        for h in &mut heights[index(middle - 6, iz)..=index(middle + 6, iz)] {
            *h = f64::from(*h).min(deck - 1.4) as f32;
        }
    }

    // Surfaces, from the ground up.
    let mut surfaces = vec![0_u8; N * N];
    by_rows(&mut surfaces, |iz, row| {
        let z = iz as f64 - HALF;
        let h = |ix: usize, iz: usize| f64::from(heights[index(ix, iz)]);
        for (ix, out) in row.iter_mut().enumerate() {
            let c = &cut[index(ix, iz)];
            let x = ix as f64 - HALF;
            let run = h((ix + 1).min(SIZE), iz) - h(ix.saturating_sub(1), iz);
            let rise = h(ix, (iz + 1).min(SIZE)) - h(ix, iz.saturating_sub(1));
            let steep = (run * run + rise * rise).sqrt() / 2.0;
            let mut surface = if steep > 0.78 + (value_noise(x / 5.0, z / 5.0, SEED + 22) - 0.5) * 0.3 { Surface::Rock } else { Surface::Grass };
            let wet = (z - creek.z[ix]).abs() - creek.half[ix];
            if wet < 2.2 + value_noise(x / 4.0, z / 4.0, SEED + 23) * 2.4 && h(ix, iz) < creek.level[ix] + 0.9 {
                surface = Surface::Gravel;
            }
            if distance(x, z, camp.x, camp.z) < camp.radius - 6.0 + value_noise(x / 6.0, z / 6.0, SEED + 24) * 6.0 {
                surface = Surface::Gravel;
            }
            if distance(x, z, lookout.x, lookout.z) < lookout.radius - 3.0 + value_noise(x / 5.0, z / 5.0, SEED + 25) * 5.0 {
                surface = Surface::Gravel;
            }
            let ragged = (value_noise(x / 2.2, z / 2.2, SEED + 26) - 0.5) * 1.1;
            if x > 60.0 && yards.iter().any(|yard| distance(x, z, yard.x, yard.z) < yard.radius - 0.6 + ragged) {
                surface = Surface::Gravel;
            }
            let reach = f64::from(c.reach);
            if c.road() == PAVED && reach < 1.5 + ragged {
                surface = if reach < 0.0 { Surface::Tarmac } else { Surface::Gravel };
            } else if reach + ragged < 0.0 {
                surface = Surface::Gravel;
                if c.road() == 1 {
                    let i = (c.owner - ROADS_APART) as usize;
                    let from_end = i.min(end - i);
                    let from_bog = from_bogs(i);
                    let firm = (from_bog - 17.0).abs() < 6.5 || from_end < 22;
                    surface = if from_bog < BOG_HALF_LENGTH {
                        Surface::Bog
                    } else if firm {
                        Surface::Gravel
                    } else {
                        Surface::Mud
                    };
                }
            }
            *out = surface as u8;
        }
    });

    let grid = Grid { size: SIZE as f64, cell_size: 1.0, cells: SIZE, heights: &heights };
    let roadside = lay_roadside(&highway, |x, z| grid.height_at(x, z));
    let ground = ValleyGround { surfaces, trail_distance: cut.iter().map(|c| c.distance).collect(), creek };
    let scene = Scene { grid, ground: &ground, yards: &yards, roadside: &roadside };
    let (saddle, elbow) = (nearest_sample(&main, 238.0, 300.0), nearest_sample(&main, -196.0, 183.0));
    let gate = |name: &str, i: usize, radius: f64| {
        let h = heading_at(&main, i);
        Checkpoint { name: Some(name.into()), x: main.x[i], z: main.z[i], radius, yaw: h.x.atan2(h.z) }
    };
    let checkpoints = vec![gate("Creek", ford + 34, 5.6), gate("Elbow", elbow, 5.6), gate("Saddle", saddle, 5.6), gate("Lookout", main.count - 36, 6.0)];
    let mut props = plant_forest(&scene);
    scatter_rocks(&scene, &mut props);
    build_landmarks(&scene, &mut props);
    props.extend(highway_solids(&highway).into_iter().map(StaticProp::Box));
    props.extend(roadside_solids(&roadside).into_iter().map(StaticProp::Box));
    let barrels = [(-15.0, 9.0), (-15.7, 9.1), (-15.35, 9.75)]
        .iter()
        .enumerate()
        .map(|(i, (dx, dz))| BarrelProp {
            id: format!("drum-{i}"),
            position: Vec3::new(camp.x + dx, camp_height + 0.445, camp.z + dz),
            mass: 24.0,
            radius: 0.29,
            half_height: 0.44,
        })
        .collect();
    let ground = Arc::new(ground);
    let map = GameMap {
        id: "valley".into(),
        version: 2,
        seed: SEED,
        size: SIZE as f64,
        cell_size: 1.0,
        cells: SIZE,
        heights,
        props,
        barrels,
        checkpoints,
        trails: vec![main, shortcut],
        highway: Some(highway),
        roadside,
        spawns: [-7.5, -2.5, 2.5, 7.5].map(|dx| SpawnPad { x: camp.x + dx, z: camp.z - 4.0, yaw: 0.0 }).to_vec(),
        ground: GroundLookup::Fixed(ground.clone()),
        ..GameMap::default()
    };
    Valley { map: Arc::new(map), ground }
}

impl Lookup for ValleyGround {
    fn surface_at(&self, map: &GameMap, x: f64, z: f64) -> Surface {
        let water = self.water_level_at(map, x, z);
        if water > f64::NEG_INFINITY && map.height_at(x, z) < water {
            return Surface::Water;
        }
        Surface::from_u8(self.surfaces[index(metre(x), metre(z))])
    }

    fn water_level_at(&self, _map: &GameMap, x: f64, z: f64) -> f64 {
        let i = metre(x);
        if (z - self.creek.z[i]).abs() < self.creek.half[i] + 6.0 {
            self.creek.level[i]
        } else {
            f64::NEG_INFINITY
        }
    }
}

/// What the roads want of one place.
#[derive(Clone, Copy)]
struct Cut {
    weight: f32,
    height: f32,
    /// Metres beyond the edge of the closest road, negative on it.
    reach: f32,
    distance: f32,
    owner: i32,
}

impl Cut {
    /// 0 for the main trail, 1 for the shortcut, 2 for the highway, -1 for none.
    #[inline]
    fn road(&self) -> i32 {
        self.owner.div_euclid(ROADS_APART)
    }
}

/// Cut and fill. Every road sample within reach has a say in the height, and the closest dominate, so that the ground stays
/// continuous between two legs of a hairpin and where roads join.
fn cut_roads(main: &Trail, shortcut: &Trail, highway: &Highway) -> Vec<Cut> {
    let mut cut = vec![Cut { weight: 0.0, height: 0.0, reach: 1e9, distance: TRAIL_REACH as f32, owner: -1 }; N * N];
    by_rows(&mut cut, |iz, row| {
        let z = iz as f64 - HALF;
        for (t, trail) in (0..).zip([main, shortcut, &highway.road]) {
            for i in 0..trail.count {
                // The land is left alone inside the tunnels and under the bridge.
                if t == PAVED && (i < highway.portals[0] || i > highway.portals[1] || (i > highway.bridge[0] && i < highway.bridge[1])) {
                    continue;
                }
                let dz = z - trail.z[i];
                if dz.abs() > TRAIL_REACH {
                    continue;
                }
                let x = trail.x[i];
                let x0 = (x + HALF - TRAIL_REACH).ceil().max(0.0) as usize;
                let x1 = (x + HALF + TRAIL_REACH).floor().min(SIZE as f64) as usize;
                for (ix, c) in (x0..=x1).zip(&mut row[x0..=x1]) {
                    let dx = ix as f64 - HALF - x;
                    let dd = dx * dx + dz * dz;
                    if dd >= TRAIL_REACH * TRAIL_REACH {
                        continue;
                    }
                    let inverse = 1.0 / (dd + 1.5);
                    let w = inverse * inverse * inverse;
                    c.weight = (f64::from(c.weight) + w) as f32;
                    c.height = (f64::from(c.height) + w * trail.y[i]) as f32;
                    let d = dd.sqrt();
                    if d - trail.half[i] < f64::from(c.reach) {
                        c.reach = (d - trail.half[i]) as f32;
                        c.owner = t * ROADS_APART + i as i32;
                    }
                    if d < f64::from(c.distance) {
                        c.distance = d as f32;
                    }
                }
            }
        }
    });
    cut
}

/// The finished ground, for whatever is put on it.
struct Scene<'a> {
    grid: Grid<'a>,
    ground: &'a ValleyGround,
    yards: &'a [Terrace],
    roadside: &'a [Placement],
}

impl Scene<'_> {
    /// True where something would stand on a terrace, or within `margin` metres of it.
    fn crowded(&self, x: f64, z: f64, margin: f64) -> bool {
        self.yards.iter().any(|yard| distance(x, z, yard.x, yard.z) < yard.radius + margin)
    }

    /// Room that a tree must leave around things beside the road. Kerb stones and rails need none.
    fn elbow_room(&self, x: f64, z: f64) -> bool {
        self.roadside.iter().all(|p| {
            let clear = match p.model {
                ModelName::Parapet | ModelName::Rail => return true,
                ModelName::Pole => 1.6,
                ModelName::BridgeBay => 6.5,
                ModelName::Gallery | ModelName::Abutment => 9.0,
                _ => 3.6,
            };
            (p.x - x).abs() > clear || (p.z - z).abs() > clear
        })
    }

    fn cell(&self, x: f64, z: f64) -> usize {
        index(metre(x), metre(z))
    }
}

const FOREST_STEP: f64 = 4.4;
const TURN: f64 = std::f64::consts::TAU;

/// Pines crowd the lower slopes, thin out toward the ridge and keep off roads, rock and water.
fn plant_forest(scene: &Scene) -> Vec<StaticProp> {
    let mut trees = Vec::new();
    let reach = ((HALF - 6.0) / FOREST_STEP).floor() as i32;
    let ValleyPlaces { camp, lookout, tower } = VALLEY;
    let ValleyGround { surfaces, trail_distance, creek } = scene.ground;
    let sight = distance(camp.x, camp.z, tower.x, tower.z);
    for gz in -reach..=reach {
        for gx in -reach..=reach {
            let x = (f64::from(gx) + (hash2(gx, gz, SEED + 60) - 0.5) * 0.85) * FOREST_STEP;
            let z = (f64::from(gz) + (hash2(gx, gz, SEED + 61) - 0.5) * 0.85) * FOREST_STEP;
            let k = scene.cell(x, z);
            let from_trail = f64::from(trail_distance[k]);
            if surfaces[k] != Surface::Grass as u8 || from_trail < 7.4 || scene.crowded(x, z, 4.0) || (from_trail < TRAIL_REACH && !scene.elbow_room(x, z)) {
                continue;
            }
            let y = scene.grid.height_at(x, z);
            let creek_gap = (z - creek.z[metre(x)]).abs();
            let stand = value_noise(x / 34.0, z / 34.0, SEED + 62) * 0.65 + value_noise(x / 12.0, z / 12.0, SEED + 63) * 0.35;
            let mut density = smoothstep(0.34, 0.6, stand) * 0.72;
            density *= 1.0 - smoothstep(122.0, 156.0, y) * 0.86;
            density *= smoothstep(9.0, 24.0, creek_gap);
            density *= smoothstep(camp.radius + 3.0, camp.radius + 22.0, distance(x, z, camp.x, camp.z));
            density *= smoothstep(lookout.radius + 12.0, lookout.radius + 60.0, distance(x, z, lookout.x, lookout.z));
            // From camp the tower stays in sight, and from the lookout so does the valley.
            let (ax, az) = (x - camp.x, z - camp.z);
            let along = (ax * (tower.x - camp.x) + az * (tower.z - camp.z)) / sight;
            let aside = (ax * (tower.z - camp.z) - az * (tower.x - camp.x)).abs() / sight;
            if along > 0.0 && along < 105.0 {
                density *= smoothstep(12.0, 26.0, aside);
            }
            if z < lookout.z && lookout.z - z < 60.0 {
                density *= smoothstep(20.0, 60.0, (x - lookout.x).abs() - (lookout.z - z) * 0.6);
            }
            // Thinner beside the road, so that the drop and the view show between the trunks.
            density *= 0.45 + 0.55 * smoothstep(9.0, 22.0, from_trail);
            if hash2(gx, gz, SEED + 64) > density {
                continue;
            }
            let spruce = value_noise(x / 48.0, z / 48.0, SEED + 65) + (hash2(gx, gz, SEED + 66) - 0.5) * 0.5 > 0.55;
            let age = hash2(gx, gz, SEED + 67);
            let tall = lerp(1.0, 0.62, smoothstep(90.0, 160.0, y));
            trees.push(StaticProp::Tree(TreeProp {
                id: format!("pine-{gx}-{gz}"),
                surface: Surface::Timber,
                species: Some(u32::from(spruce)),
                radius: 0.15 + age * 0.17,
                height: if spruce { 8.0 + age * 10.0 } else { 9.0 + age * 9.0 } * tall,
                yaw: hash2(gx, gz, SEED + 68) * TURN,
                position: Vec3::new(x, y, z),
            }));
        }
    }
    trees
}

/// Boulders along the creek, the road edges and the crags.
fn scatter_rocks(scene: &Scene, props: &mut Vec<StaticProp>) {
    let step = 7.0;
    let reach = ((HALF - 6.0) / step).floor() as i32;
    let ValleyPlaces { camp, lookout, .. } = VALLEY;
    let ValleyGround { surfaces, trail_distance, creek } = scene.ground;
    let height = |x: f64, z: f64| scene.grid.height_at(x, z);
    for gz in -reach..=reach {
        for gx in -reach..=reach {
            let x = (f64::from(gx) + (hash2(gx, gz, SEED + 80) - 0.5) * 0.9) * step;
            let z = (f64::from(gz) + (hash2(gx, gz, SEED + 81) - 0.5) * 0.9) * step;
            let k = scene.cell(x, z);
            let road = f64::from(trail_distance[k]);
            let size = 0.35 + hash2(gx, gz, SEED + 82) * hash2(gx, gz, SEED + 83) * 1.5;
            if road < 6.4 + size || scene.crowded(x, z, size + 1.0) || distance(x, z, camp.x, camp.z) < 24.0 || distance(x, z, lookout.x, lookout.z) < 16.0 {
                continue;
            }
            let creek_gap = (z - creek.z[metre(x)]).abs();
            let chance = if creek_gap < 9.0 {
                0.5
            } else if surfaces[k] == Surface::Rock as u8 {
                0.34
            } else if road < 14.0 {
                0.13
            } else {
                0.035
            };
            if hash2(gx, gz, SEED + 84) > chance {
                continue;
            }
            // Boulders roll off anything this steep.
            let (across, down) = (height(x + 1.5, z) - height(x - 1.5, z), height(x, z + 1.5) - height(x, z - 1.5));
            if across * across + down * down > 5.8 || !scene.elbow_room(x, z) {
                continue;
            }
            props.push(StaticProp::Rock(RockProp {
                id: format!("rock-{gx}-{gz}"),
                surface: Surface::Rock,
                radius: size,
                yaw: hash2(gx, gz, SEED + 85) * TURN,
                position: Vec3::new(x, height(x, z) + size * 0.12, z),
            }));
        }
    }
}

/// Solid parts of the camp and the tower. The renderer draws the matching models.
fn build_landmarks(scene: &Scene, props: &mut Vec<StaticProp>) {
    let ValleyPlaces { camp, tower, .. } = VALLEY;
    let mut put = |id: String, x: f64, z: f64, half: Vec3| {
        let position = Vec3::new(x, scene.grid.height_at(x, z) + half.y, z);
        props.push(StaticProp::Box(BoxProp { id, surface: Surface::Timber, pitch: 0.0, half, position, facing: None }));
    };
    for (i, (dx, dz)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().enumerate() {
        put(format!("tower-leg-{i}"), tower.x + dx * tower.half_base, tower.z + dz * tower.half_base, Vec3::new(0.24, 4.0, 0.24));
    }
    for (i, (dx, dz)) in [(19.0, 6.0), (17.0, -7.0), (-20.0, -4.0)].iter().enumerate() {
        put(format!("tent-{i}"), camp.x + dx, camp.z + dz, Vec3::new(1.5, 0.8, 2.0));
    }
    put("table".into(), camp.x - 14.0, camp.z + 2.0, Vec3::new(0.9, 0.38, 0.75));
}
