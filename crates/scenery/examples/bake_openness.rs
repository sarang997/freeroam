//! Works out how open every corner of every model is to the sky and writes `assets/openness.bin`. Needed only when a
//! model changes: `cargo run --release -p scenery --example bake_openness`.
use scenery::models::{bake_openness, Creatures, Props, Truck, CREATURE_NAMES};
use scenery::Mesh;

fn main() -> anyhow::Result<()> {
    let mut out = Vec::new();
    let mut keep = |name: String, mesh: &Mesh, reach: f32, ground: Option<f32>| {
        let open = bake_openness(mesh, reach, ground);
        println!("{name}: {:.2}", open.iter().map(|v| f64::from(*v)).sum::<f64>() / open.len() as f64 / 255.);
        out.push(name.len() as u8);
        out.extend(name.bytes());
        out.extend((open.len() as u32).to_le_bytes());
        out.extend(open);
    };
    let truck = Truck::load()?;
    for (name, mesh) in truck.parts() {
        // The wheels stand 0.42 m below the middle of the chassis. Parts that turn have no ground of their own.
        keep(format!("truck/{name}"), mesh, 0.9, name.starts_with("body").then_some(-0.42));
    }
    let props = Props::load()?;
    for (name, shape) in Props::names().zip(&props.shapes) {
        let (low, high) = shape.high.bounds();
        let reach = ((high[1] - low[1]) * 0.6).clamp(0.3, 1.8);
        let ground = (!name.starts_with("wheel") && name != "bridge_bay").then_some(0.);
        keep(format!("props/{name}"), &shape.high, reach, ground);
        keep(format!("props/{name}_low"), &shape.low, reach, ground);
    }
    let creatures = Creatures::load()?;
    for (name, c) in CREATURE_NAMES.iter().zip(&creatures.all) {
        keep(format!("creatures/{name}"), &c.shape.high, 0.45, Some(0.));
        keep(format!("creatures/{name}_low"), &c.shape.low, 0.45, Some(0.));
    }
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/openness.bin"), out)?;
    Ok(())
}
