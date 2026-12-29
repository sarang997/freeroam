//! The Metal renderer, through wgpu.
//!
//! `core` owns the frame: the camera, light, shadows, sky, exposure and timing. Everything that can be seen is a [`Layer`]
//! that draws itself into the passes that `core` opens. Layers know nothing of each other.
pub mod air;
pub mod birds;
pub mod bores;
pub mod core;
mod crumple;
pub mod ground;
pub mod land;
pub mod life;
pub mod people;
pub mod town;
pub mod traffic;
pub mod truck;
pub use crate::core::*;
