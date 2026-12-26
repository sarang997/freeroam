//! Sounds that this game has and the original has not: soft ground, the starter and the switches of the truck, and what
//! other vehicles do besides running their engines.

use super::dsp::{filter_loop, finish, level, noise, pink_loop, ring, round, silence, Filter, FilterKind::{Band, High, Low}, Random, Ring, Wander, FADE, ONCE, TAU};

/// Compact earth under the tread. Build the irregular grit envelope once, wrapping
/// every burst through the seam. Pitched impacts here used to sound like bubbles.
pub fn soft_earth(rate: f64) -> Vec<f32> {
    let r = &Random::new(701);
    let mut out = silence(4.3, rate);
    let n = out.len();
    let roll = filter_loop(pink_loop(n, r), rate, &[(Band, 135., 0.65), (Low, 370., 0.7)]);
    let grit = filter_loop(noise(n, r), rate, &[(High, 380., 0.7), (Low, 1850., 0.6), (Low, 3200., 0.7)]);
    let grains = clusters(n, rate, r, 245);
    for (i, swell) in Wander::new(5., r).steps(n).enumerate() {
        out[i] = (roll[i] + grit[i] * (0.035 + 0.36 * grains[i])) * (1. + 0.22 * swell as f32);
    }
    level(out, 0.12)
}

/// Broken stone has a brighter scrape and a quick, irregular attack. Use
/// noise bursts instead of ringing tones at randomly changing pitches.
pub fn dry_gravel(rate: f64) -> Vec<f32> {
    let r = &Random::new(712);
    let mut out = silence(3.7, rate);
    let n = out.len();
    let grains = clusters(n, rate, r, 410);
    let grit = filter_loop(noise(n, r), rate, &[(High, 640., 0.55), (Low, 3100., 0.65)]);
    let body = filter_loop(pink_loop(n, r), rate, &[(Band, 365., 0.6), (Low, 1150., 0.7)]);
    for (i, swell) in Wander::new(13., r).steps(n).enumerate() {
        out[i] = (body[i] + grit[i] * (0.04 + 0.75 * grains[i])) * (1. + 0.38 * swell as f32);
    }
    level(out, 0.12)
}

fn clusters(n: usize, rate: f64, r: &Random, count: usize) -> Vec<f32> {
    let mut grains = vec![0.0f32; n];
    for _ in 0..count {
        let at = (r.next() * n as f64) as usize;
        let weight = r.between(0.25, 1.);
        for _ in 0..5 {
            let start = at + (r.next() * rate * 0.045) as usize;
            let span = round(r.between(0.005, 0.024) * rate) as usize;
            let gain = (weight * r.between(0.25, 1.)) as f32;
            for i in 0..span {
                let t = i as f32 / span as f32;
                grains[(start + i) % n] += gain * (t * 10.).min(1.) * (1. - t).powi(2);
            }
        }
    }
    grains
}

/// Air drawn in by an engine that works hard, heard as a dark breath behind it.
pub fn intake(rate: f64) -> Vec<f32> {
    let r = &Random::new(702);
    let n = round(3.7 * rate) as usize;
    let low = filter_loop(pink_loop(n, r), rate, &[(Band, 190.0, 0.9)]);
    let high = filter_loop(pink_loop(n, r), rate, &[(Band, 620.0, 0.7), (Low, 1500.0, 0.7)]);
    let swell = Wander::new(8.0, r);
    let out = low.iter().zip(&high).zip(swell.steps(n)).map(|((&l, &h), swell)| ((f64::from(l) + f64::from(h) * 0.6) * (1.0 + 0.15 * swell)) as f32).collect();
    level(out, 0.12)
}

/// Seconds from the turn of the key until the engine catches.
pub const CRANKING: f64 = 0.82;

/// The starter: a clack as it meshes, then teeth that sing and slow down at each compression, and a whirr as it lets go.
pub fn starter(rate: f64) -> Vec<f32> {
    let r = &Random::new(703);
    let mut out = silence(CRANKING + 0.42, rate);
    let (from, until) = (0.07, CRANKING + 0.05);
    for (f, d, g) in [(210.0, 0.016, 0.9), (640.0, 0.008, 0.6), (1750.0, 0.004, 0.35)] {
        ring(&mut out, rate, 0.012, f, d, g, ONCE);
    }
    let mut grind = Filter::new(Band, 950.0, 0.8, rate);
    let mut soft = Filter::new(Low, 2100.0, 0.7, rate);
    let (mut tooth, mut turn) = (0.0f64, 0.0f64);
    for (i, v) in out.iter_mut().enumerate().skip((from * rate) as usize) {
        let t = i as f64 / rate - from;
        // It gathers speed as oil gives way, and runs free once the engine pulls ahead.
        let free = ((t + from - until) / 0.3).clamp(0.0, 1.0);
        let pace = 7.6 + 2.6 * (1.0 - (-t * 3.5).exp());
        turn += pace / rate;
        let squeeze = (TAU * turn).sin();
        tooth += pace * 57.0 * (1.0 - 0.1 * squeeze * (1.0 - free)) * (1.0 - 0.55 * free) / rate;
        let teeth: f64 = [(1.0, 0.5), (2.0, 0.42), (3.0, 0.2), (4.0, 0.12), (5.0, 0.05)].iter().map(|(k, g)| g * (TAU * tooth * k).sin()).sum();
        let on = (t / 0.02).min(1.0) * (1.0 - free).powi(2);
        let push = 0.62 + 0.38 * squeeze;
        let rough = grind.run(r.next() * 2.0 - 1.0) * 0.55;
        *v = (f64::from(*v) + soft.run((teeth * 0.5 + rough) * push) * on * 0.6) as f32;
    }
    // Each cylinder comes up against its air with a dull push.
    let mut at = from + 0.03;
    let mut k = 0.0;
    while at < until {
        ring(&mut out, rate, at, 62.0 + r.next() * 8.0, 0.03, 0.8, Ring { attack: 0.01, ..ONCE });
        k += 1.0;
        at = from + 0.03 + k / 9.4;
    }
    finish(out, 0.6, rate, 0.12)
}

/// A diesel that is switched off: two or three last pushes, slower and slower, and the body settling on its mounts.
pub fn engine_stop(rate: f64) -> Vec<f32> {
    let r = &Random::new(704);
    let mut out = silence(1.1, rate);
    for (at, f, g) in [(0.0, 58.0, 0.55), (0.085, 52.0, 0.75), (0.19, 45.0, 0.9), (0.33, 39.0, 0.5)] {
        ring(&mut out, rate, at, f, 0.05, g, Ring { attack: 0.014, bend: -5.0, ..ONCE });
        ring(&mut out, rate, at + 0.008, f * 3.4 * r.between(0.95, 1.05), 0.018, g * 0.3, Ring { attack: 0.004, ..ONCE });
    }
    let mut breath = Filter::new(Band, 420.0, 0.5, rate);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        *v = (f64::from(*v) + breath.run(r.next() * 2.0 - 1.0) * 0.3 * (t / 0.05).min(1.0) * (-t * 5.5).exp()) as f32;
    }
    finish(out, 0.6, rate, 0.15)
}

/// The exhaust ticking as it cools, some time after the engine has stopped.
pub fn cooling(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(710 + take);
    let mut out = silence(0.2, rate);
    let f = r.ratio(1500.0, 2700.0);
    for (k, d, g) in [(1.0, 0.011, 1.0), (2.63, 0.006, 0.45), (4.9, 0.003, 0.2), (0.31, 0.006, 0.5)] {
        ring(&mut out, rate, 0.002, f * k, d * r.between(0.8, 1.2), g, Ring { phase: r.next(), attack: 0.0004, ..ONCE });
    }
    finish(out, 0.4, rate, FADE)
}

/// The relay of the indicators: a tick, and a slightly lower tock as it lets go.
pub fn relay(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(720);
    let mut out = silence(0.09, rate);
    let k = if take == 0 { 1.0 } else { 0.8 };
    for (f, d, g) in [(1250.0, 0.0045, 1.0), (2900.0, 0.0022, 0.4), (430.0, 0.006, 0.6)] {
        ring(&mut out, rate, 0.002, f * k, d, g, Ring { phase: r.next(), attack: 0.0005, ..ONCE });
    }
    finish(out, 0.4, rate, 0.02)
}

/// A switch or a stalk on the dashboard: pressed, and home.
pub fn switch(rate: f64) -> Vec<f32> {
    let mut out = silence(0.13, rate);
    for (at, k, g) in [(0.002, 1.0, 0.5), (0.031, 0.86, 1.0)] {
        for (f, d, h) in [(720.0, 0.005, 1.0), (1650.0, 0.003, 0.6), (240.0, 0.007, 0.6)] {
            ring(&mut out, rate, at, f * k, d, g * h, Ring { attack: 0.0006, ..ONCE });
        }
    }
    finish(out, 0.4, rate, 0.02)
}

/// Seconds into [`pass_by`] at which the other vehicle is alongside.
pub const ALONGSIDE: f64 = 0.32;

/// Air pushed aside by something that goes past the other way: a buffet, and a sigh behind it.
pub fn pass_by(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(730 + take);
    let mut out = silence(1.5, rate);
    let mut buffet = Filter::new(Band, 95.0 + 12.0 * take as f64, 0.7, rate);
    let mut rush = Filter::new(Band, 520.0, 0.5, rate);
    let mut sigh = Filter::new(Band, 1250.0, 0.5, rate);
    let mut soft = Filter::new(Low, 2600.0, 0.7, rate);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate - ALONGSIDE;
        let near = (-(t / if t < 0.0 { 0.12 } else { 0.2 }).powi(2)).exp();
        let after = if t < 0.0 { near } else { (-t * 4.0).exp() };
        let [a, b, c] = [&mut buffet, &mut rush, &mut sigh].map(|f| f.run(r.next() * 2.0 - 1.0));
        *v = (a * 4.0 * near + soft.run(b * 1.5 * (near * 0.6 + after * 0.4) + c * 0.7 * after)) as f32;
    }
    finish(out, 0.7, rate, 0.2)
}
