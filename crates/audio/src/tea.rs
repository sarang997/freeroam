//! A dhaba by ear: people who talk quietly, a gas flame under a pan, steel plates and tea glasses, chairs, laughter and
//! the doors of vehicles. Nothing here is loud, and nothing has words.
use super::dsp::{filter_loop, finish, level, noise, pink_loop, ring, silence, Filter, FilterKind::{Band, High, Low}, Random, Ring, Wander, ONCE, RING};
use super::journey_sounds::{chatter, VOWELS};
use super::voices::{speak, Throat};

/// A few people at tables nearby. Low voices, long pauses, and all of it dulled as it is by a room and by manners.
pub fn murmur(rate: f64) -> Vec<f32> {
    let r = &Random::new(1301);
    let mut out = silence(9.7, rate);
    for who in 0..4 {
        let pitch = if who % 2 == 0 { r.between(96.0, 128.0) } else { r.between(178.0, 222.0) };
        chatter(&mut out, rate, r, pitch, 0.35 + 0.4 * r.next());
    }
    // Between sentences it falls nearly silent.
    let lull = Wander::new(4.0, r);
    let n = out.len();
    for (v, w) in out.iter_mut().zip(lull.steps(n)) {
        *v *= (0.62 + 0.6 * w).clamp(0.08, 1.2) as f32;
    }
    level(filter_loop(out, rate, &[(High, 130.0, 0.6), (Low, 1250.0, 0.6), (Low, 2100.0, 0.6)]), 0.07)
}

/// The breath of a gas ring, and tea that simmers on it.
pub fn stove(rate: f64) -> Vec<f32> {
    let r = &Random::new(1302);
    let mut out = silence(4.9, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let flame = filter_loop(pink_loop(n, r), rate, &[(Band, 420.0, 0.5), (Low, 1300.0, 0.7)]);
    let hiss = filter_loop(noise(n, r), rate, &[(High, 1800.0, 0.6), (Low, 4200.0, 0.6)]);
    let sway = Wander::new(6.0, r);
    for (i, w) in sway.steps(n).enumerate() {
        out[i] = flame[i] + hiss[i] * (0.07 * (1.0 + 0.6 * w)) as f32;
    }
    // Bubbles come up in small crowds.
    for _ in 0..21 {
        let at = r.next() * seconds;
        for _ in 0..r.below(7) + 3 {
            let f = r.ratio(380.0, 900.0);
            ring(&mut out, rate, (at + r.next() * 0.7) % seconds, f, 0.014, 0.05 * r.next(), Ring { phase: r.next() * 6.0, ..RING });
        }
    }
    level(out, 0.06)
}

/// Something of steel against something else of steel: partials of a thin plate.
fn steel(out: &mut [f32], rate: f64, r: &Random, at: f64, f: f64, long: f64, gain: f64) {
    for (k, d, a) in [(1.0, 1.0, 1.0), (2.32, 0.7, 0.55), (3.89, 0.5, 0.4), (5.7, 0.3, 0.25), (1.03, 0.9, 0.5)] {
        ring(out, rate, at, f * k * r.between(0.99, 1.01), long * d, gain * a, Ring { phase: r.next() * 6.0, attack: 0.0006, ..ONCE });
    }
}

/// A plate that is put down, with a spoon on it.
pub fn crockery(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1310 + take);
    let mut out = silence(0.75, rate);
    let f = r.ratio(1150.0, 1900.0);
    steel(&mut out, rate, r, 0.004, f, 0.06, 0.8);
    ring(&mut out, rate, 0.004, r.between(180.0, 240.0), 0.02, 0.9, Ring { attack: 0.002, ..ONCE });
    for k in 0..2 + r.below(3) {
        steel(&mut out, rate, r, 0.07 + 0.06 * k as f64 + 0.05 * r.next(), f * r.ratio(1.3, 2.1), 0.035, 0.32 * r.between(0.4, 1.0));
    }
    finish(out, 0.42, rate, 0.12)
}

/// A small tea glass that comes to rest on wood, or touches another.
pub fn glass(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1320 + take);
    let mut out = silence(0.5, rate);
    let f = r.ratio(2100.0, 2900.0);
    for (k, d, a) in [(1.0, 0.045, 1.0), (1.61, 0.03, 0.5), (2.7, 0.018, 0.3)] {
        ring(&mut out, rate, 0.004, f * k, d, a * 0.6, Ring { phase: r.next() * 6.0, attack: 0.0008, ..ONCE });
    }
    ring(&mut out, rate, 0.004, r.between(260.0, 340.0), 0.016, 0.8, Ring { attack: 0.0015, ..ONCE });
    finish(out, 0.36, rate, 0.1)
}

/// The legs of a chair over cement.
pub fn chair(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1330 + take);
    let mut out = silence(0.8, rate);
    let (long, f) = (r.between(0.26, 0.44), r.between(310.0, 430.0));
    let (mut body, mut grain) = (Filter::new(Band, f, 3.2, rate), Filter::new(Band, f * 3.3, 1.6, rate));
    let mut stick = 0.0f64;
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        if t > long { break }
        // It sticks and slips, thirty times each second or so.
        stick = (stick + (27.0 + 14.0 * t / long) / rate).fract();
        let on = (t / 0.05).min(1.0) * ((long - t) / 0.09).min(1.0);
        let x = (r.next() * 2.0 - 1.0) * (1.0 - stick).powi(3);
        *v = ((body.run(x) + 0.4 * grain.run(x)) * on) as f32;
    }
    ring(&mut out, rate, long + 0.02, 150.0, 0.03, 0.12, Ring { attack: 0.003, ..ONCE });
    finish(out, 0.4, rate, 0.15)
}

/// The door of a car or a lorry: the latch, and the dull body behind it.
pub fn car_door(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1340 + take);
    let mut out = silence(0.62, rate);
    let k = [1.0, 0.86, 1.12][take as usize % 3];
    for (f, d, g) in [(74.0, 0.07, 1.0), (118.0, 0.05, 0.7), (205.0, 0.03, 0.4), (430.0, 0.012, 0.25)] {
        ring(&mut out, rate, 0.012, f * k, d, g, Ring { phase: r.next(), attack: 0.004, bend: -0.6, ..ONCE });
    }
    for (at, f) in [(0.004, 1450.0), (0.034, 1120.0)] {
        ring(&mut out, rate, at, f * k, 0.006, 0.16, Ring { attack: 0.0006, ..ONCE });
    }
    let mut air = Filter::new(Low, 520.0, 0.7, rate);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        *v += (air.run(r.next() * 2.0 - 1.0) * 0.5 * (t / 0.01).min(1.0) * (-t * 26.0).exp()) as f32;
    }
    finish(out, 0.55, rate, 0.15)
}

/// Somebody laughs, not too loudly: a handful of short breaths, each lower and softer than the last.
pub fn laugh(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1350 + take);
    let mut out = silence(1.7, rate);
    let f = [142.0, 236.0, 118.0][take as usize % 3];
    let (count, pace) = (4 + r.below(3), r.between(0.155, 0.19));
    for k in 0..count {
        let t = k as f64 / count as f64;
        let p = f * (1.22 - 0.3 * t) * r.between(0.97, 1.03);
        let line = [(0.0, p * 0.92, 0.0, 0.6), (0.03, p, 1.0, 0.2), (0.075, p * 0.95, 0.6, 0.4), (0.115, p * 0.85, 0.0, 1.0)];
        speak(&mut out, rate, r, 0.05 + pace * k as f64, &line, 1.0 - 0.6 * t, Throat { open: &VOWELS[usize::from(take == 1) * 2], shut: Some(&VOWELS[1]), grit: 0.12, breath: 0.4, ..Throat::default() }, false);
    }
    let mut soft = Filter::new(Low, 2300.0, 0.6, rate);
    out.iter_mut().for_each(|v| *v = soft.run(f64::from(*v)) as f32);
    finish(out, 0.45, rate, 0.2)
}
