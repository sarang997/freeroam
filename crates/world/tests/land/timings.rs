//! How long the slow parts take: `cargo test --release -p world --test land -- --ignored --nocapture`.
use std::hint::black_box;
use std::time::Instant;

use world::*;

/// The middle one of some runs, in milliseconds.
fn time<T>(what: &str, runs: usize, mut work: impl FnMut() -> T) {
    let mut all: Vec<f64> = (0..runs)
        .map(|_| {
            let from = Instant::now();
            black_box(work());
            from.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    all.sort_by(f64::total_cmp);
    println!("{what:<34}{:8.3} ms", all[runs / 2]);
}

#[test]
#[ignore = "only prints timings"]
fn timings() {
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/himachal.world")).unwrap();
    let read = || unpack_world(&file).unwrap();
    time("unzip and decode", 9, read);
    let mut ready: Vec<WorldData> = (0..9).map(|_| read()).collect();
    time("Land::new", 9, || Land::new(ready.pop().unwrap()));
    let land = Land::new(read());
    time("sites", 1, || sites_of(&land).all.len());
    let book = sign_book(&land);
    time("signs of all roads", 1, || (0..land.roads.len()).map(|n| book.on(n).len()).sum::<usize>());
    for name in ["Manali", "Delhi", "Kaza"] {
        let p = land.data.places.iter().find(|p| p.name == name).unwrap();
        time(&format!("survey 129 x 129 at 1 m, {name}"), 41, || land.survey(p.x - 64.0, p.z - 64.0, 1.0, 129, 1.0, &[]).height[0]);
        let (tx, tz) = ((p.x / 64.0).floor() as i32, (p.z / 64.0).floor() as i32);
        time(&format!("ground tile, {name}"), 41, || make_ground_tile(&land, tx, tz, &[]).heights[0]);
    }
}
