//! Tiles of ground for physics.
use super::land::{Land, OpenTunnel};
use super::material::surface_of;
use super::things::{things_on, TileThings, TILE};

/// Metres along a tile, as a count of cells.
const CELLS: usize = TILE as usize;

/// One square of ground as physics needs it, with everything that stands on it.
#[derive(Clone, Debug)]
pub struct GroundTile {
    pub tx: i32,
    pub tz: i32,
    /// Heights at every metre, both edges included.
    pub heights: Vec<f32>,
    /// `Surface as u8` and height of water of every square metre.
    pub surfaces: Vec<u8>,
    pub water: Vec<f32>,
    pub things: TileThings,
}

/// Makes one tile of the world. The same tile is always the same, whoever makes it.
pub fn make_ground_tile(land: &Land, tx: i32, tz: i32, open: &[OpenTunnel]) -> GroundTile {
    let survey = land.survey(f64::from(tx) * TILE, f64::from(tz) * TILE, 1.0, CELLS + 1, 1.0, open);
    let mut surfaces = Vec::with_capacity(CELLS * CELLS);
    let mut water = Vec::with_capacity(CELLS * CELLS);
    for j in 0..CELLS {
        for k in j * (CELLS + 1)..j * (CELLS + 1) + CELLS {
            surfaces.push(surface_of(land, &survey, k) as u8);
            water.push(survey.water[k]);
        }
    }
    let things = things_on(land, tx, tz, &survey, open);
    GroundTile { tx, tz, heights: survey.height, surfaces, water, things }
}
