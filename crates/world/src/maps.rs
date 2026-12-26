//! The maps that do not move, by name.
use std::sync::{Arc, OnceLock};

use crate::proving_ground::create_proving_ground;
use crate::types::GameMap;
use crate::valley::{create_valley, Valley};

pub const DEFAULT_MAP: &str = "valley";

/// The valley together with what only its renderer needs. It is built once and shared.
pub fn get_valley() -> &'static Valley {
    static MADE: OnceLock<Valley> = OnceLock::new();
    MADE.get_or_init(create_valley)
}

/// Builds a map once and shares it, or returns None for an id that does not exist.
pub fn get_map(id: &str) -> Option<Arc<GameMap>> {
    static PROVING: OnceLock<Arc<GameMap>> = OnceLock::new();
    match id {
        "valley" => Some(get_valley().map.clone()),
        "proving-ground" => Some(PROVING.get_or_init(|| Arc::new(create_proving_ground())).clone()),
        _ => None,
    }
}
