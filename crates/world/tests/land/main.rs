//! Compares the land with the original in TypeScript. `node tools/golden/land-*.mjs` writes what is expected here.
mod net;
mod survey;
mod things;
mod timings;

use std::sync::{Arc, OnceLock};

use serde_json::Value;
use world::Land;

pub fn land() -> &'static Arc<Land> {
    static LAND: OnceLock<Arc<Land>> = OnceLock::new();
    LAND.get_or_init(|| {
        let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/himachal.world")).expect("the world file is in assets");
        Arc::new(Land::load(&file).expect("the world file is sound"))
    })
}

pub fn golden(name: &str) -> Value {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("golden files are JSON")
}

/// FNV-1a over 32-bit words, as in the scripts.
pub fn sum(words: impl IntoIterator<Item = u32>) -> u64 {
    u64::from(words.into_iter().fold(0x811c_9dc5_u32, |h, v| (h ^ v).wrapping_mul(0x0100_0193)))
}

pub fn sum_f32(values: &[f32]) -> u64 {
    sum(values.iter().map(|v| v.to_bits()))
}

pub fn sum_f64(values: impl IntoIterator<Item = f64>) -> u64 {
    sum(values.into_iter().flat_map(|v| {
        let bits = v.to_bits();
        [bits as u32, (bits >> 32) as u32]
    }))
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

/// A number, where null stands for -Infinity.
pub fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NEG_INFINITY)
}

pub fn off(a: f64, b: f64) -> f64 {
    if a == b { 0.0 } else { (a - b).abs() }
}
