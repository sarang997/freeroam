//! A level pad with a climb, mud, bumps, a ramp and a creek, for measuring how a truck behaves.
use std::f64::consts::PI;

use crate::noise::{hash2, lerp, smoothstep, value_noise};
use crate::surfaces::Surface;
use crate::terrain::Grid;
use crate::types::{BarrelProp, BoxProp, Checkpoint, GameMap, GroundLookup, LogProp, Lookup, SpawnPad, StaticProp, TreeProp, Vec3};

const DEG: f64 = PI / 180.0;
const SIZE: f64 = 320.0;
const CELLS: usize = 320;
const SEED: i32 = 4104;
const HILL_TOP: f64 = 8.0;
const HILL_CREST_Z: f64 = 72.0;
const CREEK_WATER: f64 = -0.42;
const CREEK_DEPTH: f64 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climb {
    pub x: f64,
    pub degrees: f64,
    pub top_z: f64,
}

impl Climb {
    pub fn start_z(&self) -> f64 {
        self.top_z - HILL_TOP / (self.degrees * DEG).tan()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mud {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bumps {
    pub x: f64,
    pub start_z: f64,
    pub count: u32,
    pub spacing: f64,
}

/// Named places on the proving ground, shared by tests and scripted drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProvingPlaces {
    pub climb20: Climb,
    pub climb30: Climb,
    pub mud: Mud,
    pub bumps: Bumps,
    /// Where the ramp starts, as (x, z).
    pub ramp: (f64, f64),
    pub creek_x: f64,
}

pub const PROVING_GROUND: ProvingPlaces = ProvingPlaces {
    climb20: Climb { x: -12.0, degrees: 20.0, top_z: HILL_CREST_Z },
    climb30: Climb { x: 12.0, degrees: 30.0, top_z: HILL_CREST_Z },
    mud: Mud { min_x: 52.0, max_x: 70.0, min_z: -70.0, max_z: 60.0 },
    bumps: Bumps { x: 32.0, start_z: -18.0, count: 10, spacing: 1.9 },
    ramp: (-28.0, 0.0),
    creek_x: -78.0,
};

fn creek_centre(z: f64) -> f64 {
    PROVING_GROUND.creek_x + 5.0 * (z / 30.0).sin()
}

fn creek_dip(x: f64, z: f64) -> f64 {
    let across = 1.0 - smoothstep(3.0, 9.0, (x - creek_centre(z)).abs());
    let along = 1.0 - smoothstep(100.0, 118.0, z.abs());
    across * along
}

fn raw_height(x: f64, z: f64) -> f64 {
    // Twin climbs: 20 degrees on the driver's right (-X), 30 degrees on the left (+X).
    let lane = smoothstep(-3.0, 3.0, x);
    let run = lerp(HILL_TOP / (20.0 * DEG).tan(), HILL_TOP / (30.0 * DEG).tan(), lane);
    let front = ((z - (HILL_CREST_Z - run)) / run).clamp(0.0, 1.0);
    let back = 1.0 - smoothstep(88.0, 122.0, z);
    let flank = 1.0 - smoothstep(24.0, 48.0, x.abs());
    let hill = HILL_TOP * front * back * flank;

    // A rim encloses the ground so that nobody drives off the edge of the world.
    let edge = x.abs().max(z.abs());
    let rolling = value_noise(x / 22.0, z / 22.0, SEED) * 5.0 + value_noise(x / 7.0, z / 7.0, SEED + 1) * 0.9;
    let rim = smoothstep(122.0, 158.0, edge) * (13.0 + rolling);

    // Gentle texture away from the level pad and the measured lanes.
    let rough = smoothstep(84.0, 100.0, x.abs()) * (value_noise(x / 6.0, z / 6.0, SEED + 2) - 0.5) * 0.7;
    hill + rim + rough * (1.0 - creek_dip(x, z)) - CREEK_DEPTH * creek_dip(x, z)
}

fn in_mud(x: f64, z: f64) -> bool {
    let m = &PROVING_GROUND.mud;
    x > m.min_x && x < m.max_x && z > m.min_z && z < m.max_z
}

fn build_props(grid: &Grid) -> Vec<StaticProp> {
    let mut props = Vec::new();

    // Offset bumps: left and right logs are staggered so that the axles cross up.
    let b = &PROVING_GROUND.bumps;
    for i in 0..b.count {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        props.push(StaticProp::Log(LogProp {
            id: format!("bump-{i}"),
            surface: Surface::Timber,
            radius: 0.42,
            half_length: 0.72,
            position: Vec3::new(b.x + side * 0.8, -0.2, b.start_z + f64::from(i) * b.spacing),
        }));
    }

    // A pitched deck whose top face starts just below grade.
    let mut ramp = |id: &str, x: f64, z: f64, half_width: f64, length: f64, degrees: f64| {
        let half_thickness = 0.15;
        let (sin, cos) = (degrees * DEG).sin_cos();
        let top_y = -0.03 + (sin * length) / 2.0;
        let top_z = z + (cos * length) / 2.0;
        props.push(StaticProp::Box(BoxProp {
            id: id.to_owned(),
            surface: Surface::Timber,
            pitch: -degrees * DEG,
            half: Vec3::new(half_width, half_thickness, length / 2.0),
            position: Vec3::new(x, top_y - cos * half_thickness, top_z + sin * half_thickness),
            facing: None,
        }));
    };
    let (x, z) = PROVING_GROUND.ramp;
    ramp("jump-ramp", x, z, 2.2, 6.0, 11.0);
    // One-sided ramp for flexing the suspension.
    ramp("flex-ramp", x - 9.0, z, 0.7, 5.0, 15.0);

    // Pines on the rim and the flanks. Rejection sampling on a jittered lattice keeps lanes clear.
    for gx in -30..=30 {
        for gz in -30..=30 {
            let x = f64::from(gx) * 5.2 + (hash2(gx, gz, SEED + 10) - 0.5) * 4.0;
            let z = f64::from(gz) * 5.2 + (hash2(gx, gz, SEED + 11) - 0.5) * 4.0;
            let edge = x.abs().max(z.abs());
            if edge > 156.0 {
                continue;
            }
            let cluster = value_noise(x / 18.0, z / 18.0, SEED + 12);
            let density = if edge > 118.0 {
                0.72
            } else if x.abs() > 92.0 {
                0.3
            } else {
                0.0
            };
            if hash2(gx, gz, SEED + 13) > density * if cluster > 0.42 { 1.0 } else { 0.25 } || creek_dip(x, z) > 0.02 {
                continue;
            }
            props.push(StaticProp::Tree(TreeProp {
                id: format!("pine-{gx}-{gz}"),
                surface: Surface::Timber,
                radius: 0.16 + hash2(gx, gz, SEED + 14) * 0.1,
                height: 6.5 + hash2(gx, gz, SEED + 15) * 6.0,
                yaw: hash2(gx, gz, SEED + 16) * PI * 2.0,
                position: Vec3::new(x, grid.height_at(x, z), z),
                species: None,
            }));
        }
    }
    props
}

/// Oil drums beside the pad: a pyramid to drive through and a loose row.
fn build_barrels() -> Vec<BarrelProp> {
    [
        (-15.3, 0.445, 14.0, 24.0),
        (-14.65, 0.445, 14.0, 24.0),
        (-14.0, 0.445, 14.0, 24.0),
        (-14.97, 1.33, 14.0, 24.0),
        (-14.32, 1.33, 14.0, 24.0),
        (-14.65, 2.215, 14.0, 24.0),
        (16.0, 0.445, -12.0, 24.0),
        (16.0, 0.445, -9.0, 170.0),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(x, y, z, mass))| BarrelProp { id: format!("barrel-{i}"), position: Vec3::new(x, y, z), mass, radius: 0.29, half_height: 0.44 })
    .collect()
}

struct ProvingLookup;

impl Lookup for ProvingLookup {
    fn surface_at(&self, map: &GameMap, x: f64, z: f64) -> Surface {
        if in_mud(x, z) {
            Surface::Mud
        } else if map.height_at(x, z) < self.water_level_at(map, x, z) {
            Surface::Water
        } else if x.abs().max(z.abs()) > 118.0 || x.abs() > 88.0 || (x.abs() > 23.0 && z > 44.0) {
            Surface::Grass
        } else {
            Surface::Gravel
        }
    }

    fn water_level_at(&self, _map: &GameMap, x: f64, z: f64) -> f64 {
        if z.abs() < 122.0 && (x - creek_centre(z)).abs() < 11.0 {
            CREEK_WATER
        } else {
            f64::NEG_INFINITY
        }
    }
}

pub fn create_proving_ground() -> GameMap {
    let at = |i: usize| i as f64 - SIZE / 2.0;
    let heights: Vec<f32> = (0..=CELLS).flat_map(|iz| (0..=CELLS).map(move |ix| raw_height(at(ix), at(iz)) as f32)).collect();
    let props = build_props(&Grid { size: SIZE, cell_size: 1.0, cells: CELLS, heights: &heights });
    let gate = |x: f64, z: f64, radius: f64, yaw: f64| Checkpoint { name: None, x, z, radius, yaw };
    GameMap {
        id: "proving-ground".into(),
        version: 3,
        seed: SEED,
        size: SIZE,
        cell_size: 1.0,
        cells: CELLS,
        heights,
        props,
        barrels: build_barrels(),
        circuit: true,
        checkpoints: vec![gate(32.0, 8.0, 7.0, 0.0), gate(-12.0, 80.0, 7.0, 0.0), gate(-92.0, -6.0, 8.0, PI), gate(0.0, -30.0, 8.0, 0.0)],
        spawns: [-7.5, -2.5, 2.5, 7.5].map(|x| SpawnPad { x, z: -45.0, yaw: 0.0 }).to_vec(),
        ground: GroundLookup::fixed(ProvingLookup),
        ..GameMap::default()
    }
}
