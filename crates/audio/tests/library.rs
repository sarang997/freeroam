//! The sounds themselves: the same as the original's, sound in themselves, and quick to make.

mod common;

use audio::bank::{all, EngineName, Name, SoundId, ENGINES};
use audio::dsp::{peak, rms};
use audio::strikes;
use common::{octaves, sounds};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    name: String,
    rate: u32,
    length: usize,
    rpm: Option<f64>,
    channels: Vec<Channel>,
}

#[derive(Deserialize)]
struct Channel {
    rms: f64,
    peak: f64,
    octaves: Vec<f64>,
    probes: Vec<f64>,
}

fn golden() -> Vec<Golden> {
    serde_json::from_str(include_str!("golden/library.json")).unwrap()
}

fn compare(name: &str, samples: &[f32], rate: u32, wanted: &Channel) -> f64 {
    assert!((rms(samples) / wanted.rms - 1.0).abs() < 1e-4, "{name} is as loud: {} and {}", rms(samples), wanted.rms);
    assert!((peak(samples) / wanted.peak - 1.0).abs() < 1e-3, "{name} peaks alike: {} and {}", peak(samples), wanted.peak);
    for (k, (got, want)) in octaves(samples, f64::from(rate)).iter().zip(&wanted.octaves).enumerate() {
        assert!((got - want).abs() < 0.1 || (*got < -60.0 && *want < -60.0), "{name}, octave {k}: {got:.2} and {want:.2} dB");
    }
    let n = wanted.probes.len();
    wanted.probes.iter().enumerate().map(|(i, want)| (f64::from(samples[((i as f64 + 0.5) * samples.len() as f64 / n as f64) as usize]) - want).abs()).fold(0.0, f64::max)
}

#[test]
fn every_sound_is_the_one_that_the_original_makes() {
    let golden = golden();
    // The player's own engine has a voice of its own, and some sounds are new.
    let ours = |name: &str| name.starts_with("truck.");
    let new = sounds().keys().filter(|name| !golden.iter().any(|g| g.name == **name)).filter(|name| !ours(name)).count();
    let coasting = ENGINES[1..].iter().map(|e| e.spec().speeds.len()).sum::<usize>();
    assert_eq!(new, 30 + coasting, "thirty takes of new sounds including the pump, and engines that coast");
    let mut worst = (0.0, String::new());
    for wanted in golden.iter().filter(|g| !ours(&g.name)) {
        let off = if wanted.name.ends_with("Echo") {
            let ears = if wanted.name == "tunnelEcho" { strikes::tunnel_echo(22050.0) } else { strikes::valley_echo(22050.0) };
            assert_eq!(ears[0].len(), wanted.length);
            ears.iter().zip(&wanted.channels).map(|(ear, wanted_ear)| compare(&wanted.name, ear, wanted.rate, wanted_ear)).fold(0.0, f64::max)
        } else {
            let sound = &sounds()[&wanted.name].1;
            assert_eq!((sound.samples.len(), sound.rate), (wanted.length, wanted.rate), "{}", wanted.name);
            assert_eq!(sound.rpm.is_some(), wanted.rpm.is_some());
            assert!((sound.rpm.unwrap_or(1.0) / wanted.rpm.unwrap_or(1.0) - 1.0).abs() < 1e-9);
            compare(&wanted.name, &sound.samples, sound.rate, &wanted.channels[0])
        };
        if off > worst.0 {
            worst = (off, wanted.name.clone());
        }
    }
    println!("[measured] furthest that any of {} samples strays from the original: {:.2e} in {}", golden.len() * 24, worst.0, worst.1);
    assert!(worst.0 < 2e-3, "{} strays by {}", worst.1, worst.0);
}

#[test]
fn no_sound_has_a_bad_sample() {
    let mut bytes = 0;
    for (name, (_, sound)) in sounds() {
        bytes += sound.samples.len() * 2;
        assert!(sound.samples.iter().all(|v| v.is_finite()), "{name}");
        assert!(peak(&sound.samples) <= 1.0, "{name}");
        assert!(rms(&sound.samples) > 0.002, "{name}");
    }
    println!("[measured] memory for every sound: {:.1} MB", bytes as f64 / 1048576.0);
    assert!(bytes < 27 << 20);
}

#[test]
fn a_sound_comes_out_the_same_every_time() {
    for id in [Name::GravelCrunch.into(), EngineName::Truck.at(1, 2), Name::Sheep.take(3)] {
        assert_eq!(id.bake().samples, sounds()[&id.name()].1.samples);
    }
}

#[test]
fn loops_join_without_a_tick() {
    for (name, (_, sound)) in sounds().iter().filter(|(_, (_, sound))| sound.looped) {
        let s = &sound.samples;
        let largest = s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let seam = (s[0] - s[s.len() - 1]).abs();
        assert!(seam <= largest * 1.05, "{name} ticks: {seam} against {largest}");
        let mean = s.iter().map(|&v| f64::from(v)).sum::<f64>() / s.len() as f64;
        assert!(mean.abs() < 0.01, "{name} is off centre");
    }
}

#[test]
fn one_off_sounds_die_away_before_they_stop() {
    for (name, (_, sound)) in sounds().iter().filter(|(_, (_, sound))| !sound.looped) {
        assert!(sound.samples[sound.samples.len() - 1].abs() < 0.004, "{name}");
    }
}

/// Pitch in hertz of the loudest quarter of a second, by lining the sound up with itself.
fn pitch_of(name: &str, least: f64, most: f64) -> f64 {
    let (_, sound) = &sounds()[name];
    let rate = f64::from(sound.rate);
    let window = (rate * 0.24).round() as usize;
    let all = &sound.samples;
    let from = (0..=all.len() - window).step_by((window as f64 / 6.0).round() as usize).max_by(|&a, &b| rms(&all[a..a + window]).total_cmp(&rms(&all[b..b + window]))).unwrap();
    let part = &all[from..from + window];
    let alike = |lag: usize| part.iter().zip(&part[lag..]).map(|(a, b)| f64::from(a * b)).sum::<f64>() / (part.len() - lag) as f64;
    let found = ((rate / most).floor() as usize..=(rate / least).ceil() as usize).max_by(|&a, &b| alike(a).total_cmp(&alike(b))).unwrap();
    rate / found as f64
}

#[test]
fn animals_call_at_the_pitch_that_they_have() {
    let animals: [(&[&str], f64, f64); 10] = [
        (&["sheep0", "sheep1", "sheep2"], 150.0, 300.0), (&["sheep3"], 360.0, 520.0), (&["goat0", "goat1", "goat2"], 250.0, 460.0), (&["cow0", "cow1"], 85.0, 190.0), (&["yak0", "yak1"], 45.0, 100.0),
        (&["streetDog0", "streetDog1"], 380.0, 720.0), (&["shepherdDog0", "shepherdDog1"], 150.0, 300.0), (&["rooster0", "rooster1"], 550.0, 1050.0), (&["longHorns"], 50.0, 66.0),
        (&["shout0", "shout1", "shout2"], 140.0, 310.0),
    ];
    for (names, least, most) in animals {
        for name in names {
            let pitch = pitch_of(name, least * 0.6, most * 1.6);
            assert!(pitch > least && pitch < most, "{name} calls at {pitch} Hz");
        }
    }
}

/// Share of the energy that lies above a frequency.
fn above(name: &str, f: f64) -> f64 {
    let (_, sound) = &sounds()[name];
    let k = 1.0 - ((-std::f64::consts::TAU * f) / f64::from(sound.rate)).exp();
    let (mut smooth, mut again, mut low, mut whole) = (0.0, 0.0, 0.0, 0.0);
    for &v in &sound.samples {
        let v = f64::from(v);
        smooth += (v - smooth) * k;
        again += (smooth - again) * k;
        low += again * again;
        whole += v * v;
    }
    1.0 - low / whole
}

#[test]
fn far_thunder_is_low_and_rain_and_insects_are_high() {
    for take in 0..3 {
        assert!(above(&format!("thunderFar{take}"), 300.0) < 0.35);
        // A crack close by still has an edge, which the far one has lost.
        assert!(above(&format!("thunderNear{take}"), 1000.0) > above(&format!("thunderFar{take}"), 1000.0) * 2.0);
    }
    for name in ["rainGround", "wetRoad", "nightInsects", "fieldCrickets"] {
        assert!(above(name, 1500.0) > 0.6, "{name}");
    }
    assert!(above("rainRoof", 1500.0) < above("rainGround", 1500.0));
    assert!(above("bigRiver", 1500.0) < above("creek", 1500.0) + 0.2);
}

#[test]
fn thunder_starts_with_a_crack_only_when_it_is_near() {
    let early = |name: String| {
        let (_, sound) = &sounds()[&name];
        rms(&sound.samples[..(f64::from(sound.rate) * 0.4) as usize]) / rms(&sound.samples)
    };
    for take in 0..3 {
        assert!(early(format!("thunderNear{take}")) > 1.3);
        assert!(early(format!("thunderFar{take}")) < 1.2);
    }
}

#[test]
fn sounds_of_the_journey_leave_room_above_them_and_no_two_takes_are_the_same() {
    for id in all().filter(|&id| id >= Name::RainGround.into() && id < EngineName::Truck.at(0, 0)) {
        assert!(peak(&sounds()[&id.name()].1.samples) < 0.98, "{}", id.name());
    }
    for name in [Name::Sheep, Name::StreetDog, Name::RockHit, Name::ThunderNear] {
        assert_ne!(sounds()[&name.take(0).name()].1.samples, sounds()[&name.take(1).name()].1.samples);
    }
}

/// Strength of one frequency, by correlation with a sine and a cosine.
fn strength(samples: &[f32], rate: f64, f: f64) -> f64 {
    let (mut a, mut b) = (0.0, 0.0);
    for (i, &v) in samples.iter().enumerate() {
        let (sin, cos) = (std::f64::consts::TAU * f * i as f64 / rate).sin_cos();
        a += f64::from(v) * cos;
        b += f64::from(v) * sin;
    }
    a.hypot(b) / samples.len() as f64
}

/// Every loop of every engine, with the engine, the speed it was meant for and its place in the row.
fn engine_loops() -> impl Iterator<Item = (EngineName, f64, SoundId)> {
    ENGINES.into_iter().flat_map(|engine| {
        (0..engine.loads().len()).flat_map(move |load| engine.spec().speeds.iter().enumerate().map(move |(k, &speed)| (engine, speed, engine.at(load, k))))
    })
}

#[test]
fn engines_fire_at_the_right_pitch_with_enough_above_the_bass_for_small_speakers() {
    for (engine, speed, id) in engine_loops() {
        let (_, sound) = &sounds()[&id.name()];
        let (rate, rpm, s) = (f64::from(sound.rate), sound.rpm.unwrap(), &sound.samples);
        assert!((rpm / speed - 1.0).abs() < 0.001);
        let firing = rpm / 120.0 * engine.spec().cylinders as f64;
        // A four-stroke engine sounds only multiples of half its firing rate or slower, never notes in between.
        let on: f64 = [1.0, 2.0, 3.0, 4.0].iter().map(|k| strength(s, rate, firing * k)).sum();
        let off: f64 = [1.37, 2.41, 3.33].iter().map(|k| strength(s, rate, firing * k)).sum();
        assert!(on > off * 5.0, "{engine:?} at {speed}");
        let k = 1.0 - ((-std::f64::consts::TAU * 200.0) / rate).exp();
        let (mut smooth, mut low) = (0.0, 0.0);
        for &v in s {
            smooth += (f64::from(v) - smooth) * k;
            low += smooth * smooth;
        }
        assert!(1.0 - low / s.len() as f64 / rms(s).powi(2) > 0.08, "{engine:?} at {speed} is all bass");
    }
}

#[test]
fn every_loop_of_one_engine_is_the_same_number_of_cycles_long() {
    for (engine, _, id) in engine_loops() {
        let (_, sound) = &sounds()[&id.name()];
        let cycles = sound.samples.len() as f64 / f64::from(sound.rate) * (sound.rpm.unwrap() / 120.0);
        assert!((cycles - engine.spec().cycles as f64).abs() < 1e-6);
    }
}

/// Notes that rise as they fade, which is what a bubble does and what makes a sound wet.
#[test]
fn a_muddy_road_is_dull_and_does_not_sound_like_water() {
    let at = |name: &str| {
        let (_, s) = &sounds()[name];
        octaves(&s.samples, f64::from(s.rate))
    };
    let (mud, brook) = (at("softEarth"), at("creek"));
    // Water lives between 350 Hz and 1.4 kHz, earth below that.
    let power = |bands: &[f64]| bands.iter().map(|v| 10f64.powf(v / 10.0)).sum::<f64>();
    println!("[measured] share above 350 Hz: mud {:.3}, brook {:.3}, the old mud {:.3}", power(&mud[4..]), power(&brook[4..]), power(&at("mudSquelch")[4..]));
    assert!(power(&mud[4..]) < 0.25 && power(&brook[4..]) > 0.75);
}

#[test]
fn the_starter_ends_when_the_engine_has_caught() {
    let (_, s) = &sounds()["starter"];
    let part = |a: f64, b: f64| rms(&s.samples[(a * f64::from(s.rate)) as usize..(b * f64::from(s.rate)) as usize]);
    let turning = part(0.2, audio::cabin::CRANKING);
    assert!(turning > 0.05 && part(audio::cabin::CRANKING + 0.25, audio::cabin::CRANKING + 0.4) < turning * 0.2);
}
