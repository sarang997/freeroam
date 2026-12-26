//! What the simulation and the renderer need to agree on. Units are metres, Y is up and +Z is the forward axis of a truck
//! with zero yaw.
use std::sync::Arc;

use crate::highway::Highway;
use crate::roadside::Placement;
use crate::surfaces::{Surface, SurfaceId};
use crate::terrain::Grid;
use crate::trail::Trail;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Quat {
    pub const IDENTITY: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    #[inline]
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// A place or a direction on the ground: every `{ x, z }` of the original.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Xz {
    pub x: f64,
    pub z: f64,
}

impl Xz {
    #[inline]
    pub const fn new(x: f64, z: f64) -> Self {
        Self { x, z }
    }
}

/// Pose for a truck standing on the ground. Yaw 0 faces +Z, and positive yaw turns left toward +X.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpawnPad {
    pub x: f64,
    pub z: f64,
    pub yaw: f64,
}

/// Box with half extents, pitched about +X by `pitch` radians, or turned so that its +Z points along `facing`.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxProp {
    pub id: String,
    pub position: Vec3,
    pub surface: SurfaceId,
    pub half: Vec3,
    pub pitch: f64,
    pub facing: Option<Xz>,
}

/// Log lying along the X axis.
#[derive(Clone, Debug, PartialEq)]
pub struct LogProp {
    pub id: String,
    pub position: Vec3,
    pub surface: SurfaceId,
    pub radius: f64,
    pub half_length: f64,
}

/// Upright pine. Only the trunk collides.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeProp {
    pub id: String,
    pub position: Vec3,
    pub surface: SurfaceId,
    pub radius: f64,
    pub height: f64,
    pub yaw: f64,
    /// Selects the shape to draw.
    pub species: Option<u32>,
}

/// Boulder, partly buried. It collides as a sphere.
#[derive(Clone, Debug, PartialEq)]
pub struct RockProp {
    pub id: String,
    pub position: Vec3,
    pub surface: SurfaceId,
    pub radius: f64,
    pub yaw: f64,
}

/// Loose object that trucks can knock about.
#[derive(Clone, Debug, PartialEq)]
pub struct BarrelProp {
    pub id: String,
    pub position: Vec3,
    pub radius: f64,
    pub half_height: f64,
    /// Kilograms.
    pub mass: f64,
}

/// Ordered gate on the course.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checkpoint {
    pub name: Option<String>,
    pub x: f64,
    pub z: f64,
    pub radius: f64,
    pub yaw: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GatePost {
    pub radius: f64,
    pub height: f64,
    pub margin: f64,
}

/// Bamboo posts either side of a gate. They are solid, so rendering and physics share this.
pub const GATE_POST: GatePost = GatePost { radius: 0.07, height: 4.2, margin: 1.5 };

/// The left post, then the right one.
pub fn gate_posts(gate: &Checkpoint) -> [Xz; 2] {
    let reach = gate.radius + GATE_POST.margin;
    [1.0, -1.0].map(|side| Xz::new(gate.x + gate.yaw.cos() * reach * side, gate.z - gate.yaw.sin() * reach * side))
}

#[derive(Clone, Debug, PartialEq)]
pub enum StaticProp {
    Box(BoxProp),
    Log(LogProp),
    Tree(TreeProp),
    Rock(RockProp),
}

impl StaticProp {
    pub fn id(&self) -> &str {
        match self {
            Self::Box(p) => &p.id,
            Self::Log(p) => &p.id,
            Self::Tree(p) => &p.id,
            Self::Rock(p) => &p.id,
        }
    }

    pub fn position(&self) -> Vec3 {
        match self {
            Self::Box(p) => p.position,
            Self::Log(p) => p.position,
            Self::Tree(p) => p.position,
            Self::Rock(p) => p.position,
        }
    }

    pub fn surface(&self) -> SurfaceId {
        match self {
            Self::Box(p) => p.surface,
            Self::Log(p) => p.surface,
            Self::Tree(p) => p.surface,
            Self::Rock(p) => p.surface,
        }
    }
}

/// Ground whose surface and water follow a rule instead of a table, as in the valley and the proving ground. `map` is the
/// map that asks, so that a rule can read its heights.
pub trait Lookup: Send + Sync {
    fn surface_at(&self, map: &GameMap, x: f64, z: f64) -> Surface;
    /// Water surface height, or -Infinity where there is none.
    fn water_level_at(&self, map: &GameMap, x: f64, z: f64) -> f64;
}

/// How a map answers `surface_at` and `water_level_at`.
///
/// The original keeps two closures here. Wheels ask thousands of times a second, so the two cases that exist are an enum:
/// the window is a plain table look-up that the compiler can inline, and only fixed maps pay for a call through a pointer.
/// There are no locks. Whoever moves the window owns the map, and writes `heights`, `surfaces` and `water` through
/// `&mut GameMap` between steps. What rain and snow do to a surface is the business of the simulation, not of the map.
#[derive(Clone)]
pub enum GroundLookup {
    /// An `Arc` and not a `Box`, so that a map that took a second to build can be cloned for another room.
    Fixed(Arc<dyn Lookup>),
    /// Surface and water of every cell of a window that moves across the world. Row-major by z then x, `cells * cells` long.
    Window {
        /// `Surface as u8`.
        surfaces: Vec<u8>,
        /// Height of water, or -Infinity where there is none and on tarmac, where a bridge carries the road over it.
        water: Vec<f32>,
    },
}

impl GroundLookup {
    pub fn fixed(lookup: impl Lookup + 'static) -> Self {
        Self::Fixed(Arc::new(lookup))
    }
}

/// Everything the simulation and the renderer need to agree on.
#[derive(Clone)]
pub struct GameMap {
    pub id: String,
    /// Bump whenever heights, surfaces or static colliders change.
    pub version: u32,
    pub seed: i32,
    /// Edge length of the square terrain, centred on the origin.
    pub size: f64,
    /// Spacing of the shared height grid.
    pub cell_size: f64,
    /// Row-major by z then x: `heights[iz * (cells + 1) + ix]`.
    pub heights: Vec<f32>,
    pub cells: usize,
    pub props: Vec<StaticProp>,
    pub barrels: Vec<BarrelProp>,
    pub checkpoints: Vec<Checkpoint>,
    /// True when the last checkpoint leads back to the first.
    pub circuit: bool,
    pub spawns: Vec<SpawnPad>,
    /// Named routes across the map.
    pub trails: Vec<Trail>,
    /// True for a window that moves across a larger world. Its heights and solids then come and go.
    pub roaming: bool,
    /// The road that traffic uses, where there is one.
    pub highway: Option<Highway>,
    /// What stands along that road.
    pub roadside: Vec<Placement>,
    pub ground: GroundLookup,
}

/// An empty map without heights, for `GameMap { id, heights, ..GameMap::default() }`.
impl Default for GameMap {
    fn default() -> Self {
        Self {
            id: String::new(),
            version: 1,
            seed: 0,
            size: 0.0,
            cell_size: 1.0,
            heights: Vec::new(),
            cells: 0,
            props: Vec::new(),
            barrels: Vec::new(),
            checkpoints: Vec::new(),
            circuit: false,
            spawns: Vec::new(),
            trails: Vec::new(),
            roaming: false,
            highway: None,
            roadside: Vec::new(),
            ground: GroundLookup::Window { surfaces: Vec::new(), water: Vec::new() },
        }
    }
}

impl GameMap {
    /// The heights alone.
    #[inline]
    pub fn grid(&self) -> Grid<'_> {
        Grid { size: self.size, cell_size: self.cell_size, cells: self.cells, heights: &self.heights }
    }

    /// The cell that holds a place. Places outside count as the nearest cell.
    #[inline]
    pub fn cell_at(&self, x: f64, z: f64) -> usize {
        let last = self.cells as f64 - 1.0;
        let to = |v: f64| ((v + self.size / 2.0) / self.cell_size).floor().max(0.0).min(last) as usize;
        to(z) * self.cells + to(x)
    }

    #[inline]
    pub fn surface_at(&self, x: f64, z: f64) -> Surface {
        match &self.ground {
            GroundLookup::Window { surfaces, .. } => Surface::from_u8(surfaces[self.cell_at(x, z)]),
            GroundLookup::Fixed(rule) => rule.surface_at(self, x, z),
        }
    }

    /// Water surface height, or -Infinity where there is none.
    #[inline]
    pub fn water_level_at(&self, x: f64, z: f64) -> f64 {
        match &self.ground {
            GroundLookup::Window { water, .. } => f64::from(water[self.cell_at(x, z)]),
            GroundLookup::Fixed(rule) => rule.water_level_at(self, x, z),
        }
    }

    /// Exact height of the ground. The same as [`crate::height_at`].
    #[inline]
    pub fn height_at(&self, x: f64, z: f64) -> f64 {
        self.grid().height_at(x, z)
    }
}
