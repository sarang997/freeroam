//! Opens the loudspeakers, plays an engine for three seconds, and tells whether the device asked for it.
//! `listen 0.5` sets the volume, which is next to nothing otherwise.
use audio::bank::EngineName;
use audio::mixer::BONNET;
use audio::output::Output;
use std::time::{Duration, Instant};

fn main() {
    let volume = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.03);
    let begun = Instant::now();
    let output = Output::open();
    let mut desk = loop {
        match output.desk() {
            Some(desk) => break desk,
            None if begun.elapsed().as_secs() > 10 => return println!("there is no sound on this machine"),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    println!("ready after {:.0} ms", begun.elapsed().as_secs_f64() * 1000.0);
    let (from, played) = (Instant::now(), desk.now());
    desk.volume(volume);
    let engine = desk.engine(EngineName::Truck, BONNET, 800.0).expect("a voice");
    for frame in 0..180 {
        let t = frame as f32 / 180.0;
        desk.rev(&engine, 800.0 + 2600.0 * t, t, 0.6, 1.0, 0.03);
        desk.publish();
        std::thread::sleep(Duration::from_millis(16));
    }
    println!("{:.2} s went by, and {:.2} s were played", from.elapsed().as_secs_f64(), desk.now() - played);
}
