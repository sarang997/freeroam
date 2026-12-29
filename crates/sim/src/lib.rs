//! Fixed-step simulation. Never touches graphics or the clock on the wall.
//!
//! [`SimWorld`] owns a map, the physics and everything that moves in them. The four wheels of a [`Truck`], its engine and
//! its winch are worked out here. Rapier only finds and resolves collisions.

pub mod birds;
pub mod fuel;
pub mod clock;
pub mod controls;
pub mod drives;
pub mod drivetrain;
pub mod ground;
pub mod journey;
pub mod math;
pub mod physics;
pub mod state;
mod impact;
pub use impact::Damage;
pub mod traffic;
pub mod truck;
pub mod tuning;
pub mod tyre;
pub mod winch;
/// Hidden, or `use sim::*` would bring a second `world` beside the crate with the maps.
pub(crate) mod world;

pub use crate::world::*;
pub use clock::*;
pub use controls::*;
pub use drives::*;
pub use drivetrain::*;
pub use ground::*;
pub use journey::*;
pub use math::*;
pub use physics::{Physics, RayHit};
pub use rapier3d as rapier;
pub use state::*;
pub use traffic::*;
pub use truck::*;
pub use tuning::*;
pub use tyre::*;
pub use winch::*;
