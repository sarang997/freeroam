//! How long each sound takes to make, on one processor.
use audio::bank::all;
use std::time::Instant;

fn main() {
    let mut costs: Vec<(f64, String)> = all()
        .map(|id| {
            let began = Instant::now();
            std::hint::black_box(id.bake());
            (began.elapsed().as_secs_f64() * 1000.0, id.name())
        })
        .collect();
    costs.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{:.0} ms in all", costs.iter().map(|c| c.0).sum::<f64>());
    for (ms, name) in &costs[..30] {
        println!("{ms:6.1} ms  {name}");
    }
}
