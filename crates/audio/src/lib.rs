//! Every sound is synthesised, mixed and placed here.
// The original says 6.28, and its sounds are compared with these sample by sample.
#![allow(clippy::approx_constant, clippy::type_complexity, clippy::too_many_arguments, clippy::needless_range_loop, clippy::comparison_chain)]
pub mod animals;
pub mod bank;
pub mod cabin;
pub mod dsp;
pub mod engines;
mod filters;
pub mod journey_sounds;
pub mod library;
mod limiter;
pub mod mixer;
pub mod output;
mod param;
mod rooms;
pub mod strikes;
pub mod tea;
pub mod textures;
pub mod voices;
pub mod wildlife;
