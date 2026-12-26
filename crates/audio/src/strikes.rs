//! One-off sounds: knocks, clunks, hisses, horns and bells. And how a place answers back.

use std::f64::consts::PI;

use super::dsp::{filter_loop, finish, noise, peak, ring, round, silence, soften, Filter, FilterKind::{Band, High, Low}, Random, Ring, FADE, ONCE, TAU};

/// Frequency compared with the lowest, seconds to fade and strength.
type Mode = (f64, f64, f64);

#[allow(clippy::too_many_arguments)]
fn strike(out: &mut [f32], rate: f64, r: &Random, at: f64, base: f64, gain: f64, modes: &[Mode], spread: f64) {
    for &(k, decay, g) in modes {
        ring(out, rate, at, base * k * r.between(1.0 - spread, 1.0 + spread), decay * r.between(0.85, 1.15), gain * g * r.between(0.7, 1.2), Ring { phase: r.next() * 1.2, ..ONCE });
    }
}

/// How far the pitches of a struck thing stray, unless it is a bell.
const SPREAD: f64 = 0.02;
/// Seconds in which a burst of noise starts.
const SUDDEN: f64 = 0.0006;

/// A burst of filtered noise that starts at once and dies away.
#[allow(clippy::too_many_arguments)]
fn burst(out: &mut [f32], rate: f64, r: &Random, at: f64, frequency: f64, q: f64, decay: f64, gain: f64, attack: f64) {
    let mut filter = Filter::new(Band, frequency, q, rate);
    let start = round(at * rate) as usize;
    let fall = (-1.0 / (decay * rate)).exp();
    let mut a = gain;
    for (i, v) in out.iter_mut().skip(start).enumerate() {
        if a <= gain * 1e-4 {
            break;
        }
        *v = (f64::from(*v) + filter.run(r.next() * 2.0 - 1.0) * a * (i as f64 / (attack * rate)).min(1.0)) as f32;
        a *= fall;
    }
}

/// The body dropping onto its springs or bump stops. Mostly weight, with everything loose joining in.
pub fn thump(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(100 + take);
    let mut out = silence(0.55, rate);
    strike(&mut out, rate, r, 0.0, r.between(52.0, 62.0), 1.0, &[(1.0, 0.055, 0.8), (1.72, 0.04, 0.75), (2.9, 0.03, 0.7), (5.1, 0.022, 0.6), (8.3, 0.013, 0.45)], SPREAD);
    ring(&mut out, rate, 0.0, r.between(88.0, 104.0), 0.03, 0.8, Ring { bend: -14.0, ..ONCE });
    burst(&mut out, rate, r, 0.0, 420.0, 0.6, 0.02, 2.6, SUDDEN);
    burst(&mut out, rate, r, 0.004, 1700.0, 0.7, 0.012, 0.35, SUDDEN);
    for _ in 0..7 {
        strike(&mut out, rate, r, r.between(0.006, 0.12), r.ratio(620.0, 2400.0), 0.05 * r.next(), &[(1.0, 0.012, 1.0), (1.63, 0.009, 0.7), (2.71, 0.006, 0.5)], SPREAD);
    }
    finish(out, 0.85, rate, FADE)
}

/// Metal hitting something that does not give way.
pub fn crash(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(120 + take);
    let mut out = silence(1.1, rate);
    strike(&mut out, rate, r, 0.0, r.between(74.0, 92.0), 1.1, &[(1.0, 0.05, 1.0), (2.1, 0.035, 0.7)], SPREAD);
    strike(
        &mut out, rate, r, 0.0, r.between(170.0, 230.0), 0.8,
        &[(1.0, 0.06, 1.0), (1.41, 0.055, 0.8), (2.17, 0.045, 0.7), (2.93, 0.04, 0.6), (4.4, 0.03, 0.45), (6.3, 0.022, 0.35), (9.1, 0.016, 0.25)], SPREAD,
    );
    burst(&mut out, rate, r, 0.0, 900.0, 0.4, 0.045, 2.2, SUDDEN);
    burst(&mut out, rate, r, 0.002, 3100.0, 0.5, 0.022, 1.1, SUDDEN);
    // Panels crumple in a rush of small cracks that thins out.
    for _ in 0..42 {
        let at = 0.24 * r.next().powi(2);
        strike(&mut out, rate, r, at, r.ratio(380.0, 2900.0), 0.34 * r.next() * (1.0 - at * 3.0), &[(1.0, 0.013, 1.0), (1.59, 0.01, 0.6), (2.83, 0.007, 0.4)], SPREAD);
    }
    // Then glass and trim settle.
    for _ in 0..16 {
        strike(&mut out, rate, r, r.between(0.12, 0.75), r.ratio(2300.0, 6400.0), 0.045 * r.next().powi(2), &[(1.0, 0.02, 1.0), (1.47, 0.014, 0.6)], SPREAD);
    }
    for v in &mut out {
        *v = soften(f64::from(*v) * 0.42) as f32;
    }
    finish(out, 0.95, rate, 0.05)
}

/// Bodywork dragged along rock.
pub fn scrape(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(140 + take);
    let mut out = silence(0.8, rate);
    let n = out.len();
    let grind = noise(n, r);
    let grind = filter_loop(grind, rate, &[(Band, r.between(900.0, 1500.0), 0.7)]);
    let mut catches = 0.0;
    for i in 0..n {
        if r.next() < 130.0 / rate {
            catches = 0.4 + r.next();
        }
        catches *= 0.9985;
        let t = i as f64 / n as f64;
        out[i] = (f64::from(grind[i]) * catches * (PI * t.powf(0.6)).sin().max(0.0).powf(1.3) * 1.8) as f32;
    }
    for _ in 0..46 {
        strike(&mut out, rate, r, r.between(0.0, 0.62), r.ratio(290.0, 1900.0), 0.13 * r.next(), &[(1.0, 0.018, 1.0), (2.3, 0.01, 0.6), (3.9, 0.006, 0.4)], SPREAD);
    }
    finish(out, 0.7, rate, 0.06)
}

/// An empty steel barrel.
pub fn barrel(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(160 + take);
    let mut out = silence(1.3, rate);
    strike(
        &mut out, rate, r, 0.0, r.between(118.0, 136.0), 1.0,
        &[(1.0, 0.17, 0.8), (1.67, 0.2, 1.0), (2.31, 0.15, 0.85), (3.12, 0.13, 0.7), (4.26, 0.1, 0.55), (5.83, 0.07, 0.4), (8.1, 0.045, 0.3), (11.7, 0.03, 0.2)], 0.03,
    );
    burst(&mut out, rate, r, 0.0, 1500.0, 0.5, 0.007, 1.1, SUDDEN);
    finish(out, 0.85, rate, 0.08)
}

/// A stone kicked against the floor, or a wheel dropping off a ledge.
pub fn knock(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(180 + take);
    let mut out = silence(0.22, rate);
    strike(&mut out, rate, r, 0.0, r.between(180.0, 330.0), 1.0, &[(1.0, 0.018, 1.0), (1.8, 0.014, 0.8), (3.4, 0.009, 0.6), (6.1, 0.005, 0.4)], SPREAD);
    burst(&mut out, rate, r, 0.0, 2300.0, 0.7, 0.004, 0.9, SUDDEN);
    finish(out, 0.7, rate, FADE)
}

/// A truck dropping into water.
pub fn plunge(rate: f64) -> Vec<f32> {
    let r = &Random::new(200);
    let mut out = silence(1.7, rate);
    burst(&mut out, rate, r, 0.0, 330.0, 0.5, 0.12, 2.4, 0.01);
    burst(&mut out, rate, r, 0.02, 1500.0, 0.35, 0.26, 1.7, 0.03);
    burst(&mut out, rate, r, 0.09, 4200.0, 0.4, 0.34, 0.5, 0.08);
    for _ in 0..240 {
        let at = 0.05 + 1.3 * r.next().powf(1.7);
        ring(&mut out, rate, at, r.ratio(380.0, 3200.0), r.between(0.003, 0.012), 0.24 * r.next().powi(2) * (1.4 - at), Ring { bend: r.between(2.0, 9.0), attack: 0.001, ..ONCE });
    }
    finish(out, 0.8, rate, 0.15)
}

/// The gearbox taking up the next ratio.
pub fn shift(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(210 + take);
    let mut out = silence(0.26, rate);
    strike(&mut out, rate, r, 0.0, r.between(92.0, 112.0), 0.9, &[(1.0, 0.022, 1.0), (2.4, 0.014, 0.6), (5.3, 0.007, 0.4)], SPREAD);
    strike(&mut out, rate, r, r.between(0.026, 0.04), r.between(390.0, 520.0), 0.3, &[(1.0, 0.01, 1.0), (2.1, 0.007, 0.7), (3.7, 0.004, 0.5)], SPREAD);
    finish(out, 0.55, rate, FADE)
}

/// The transfer case lever going home: a long slide of metal, then a solid clunk.
pub fn range(rate: f64) -> Vec<f32> {
    let r = &Random::new(220);
    let mut out = silence(0.5, rate);
    for n in 0..9 {
        let n = f64::from(n);
        strike(&mut out, rate, r, n * 0.011 + r.next() * 0.004, r.ratio(800.0, 1700.0), 0.13 + n * 0.012, &[(1.0, 0.005, 1.0), (2.3, 0.004, 0.6)], SPREAD);
    }
    strike(&mut out, rate, r, 0.125, 128.0, 1.0, &[(1.0, 0.035, 1.0), (2.05, 0.026, 0.8), (3.9, 0.016, 0.7), (7.2, 0.009, 0.5)], SPREAD);
    burst(&mut out, rate, r, 0.125, 1300.0, 0.7, 0.006, 0.8, SUDDEN);
    finish(out, 0.8, rate, FADE)
}

/// The ratchet of a handbrake lever.
pub fn handbrake(rate: f64) -> Vec<f32> {
    let r = &Random::new(230);
    let mut out = silence(0.34, rate);
    for n in 0..7 {
        let n = f64::from(n);
        strike(&mut out, rate, r, 0.004 + n * 0.031 + r.next() * 0.004, 1450.0 + n * 40.0, 0.6 + 0.05 * n, &[(1.0, 0.004, 1.0), (1.9, 0.003, 0.8), (3.3, 0.002, 0.6), (0.3, 0.007, 0.5)], SPREAD);
    }
    finish(out, 0.5, rate, FADE)
}

/// Boost let go when the throttle shuts.
pub fn blow_off(rate: f64) -> Vec<f32> {
    let r = &Random::new(240);
    let out = noise(silence(0.5, rate).len(), r);
    let mut out = filter_loop(out, rate, &[(Band, 3100.0, 0.7)]);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        *v = (f64::from(*v) * (t / 0.012).min(1.0) * (-t / 0.085).exp() * (0.72 + 0.28 * (TAU * (31.0 - 22.0 * t) * t).sin())) as f32;
    }
    finish(out, 0.5, rate, 0.05)
}

/// Air brakes letting go on a lorry or a bus.
pub fn air_brake(rate: f64) -> Vec<f32> {
    let r = &Random::new(250);
    let out = noise(silence(1.15, rate).len(), r);
    let mut out = filter_loop(out, rate, &[(High, 1500.0, 0.6), (Low, 8200.0, 0.6)]);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let first = (t / 0.006).min(1.0) * (-t / 0.17).exp();
        let second = if t > 0.3 { 0.4 * ((t - 0.3) / 0.01).min(1.0) * (-(t - 0.3) / 0.2).exp() } else { 0.0 };
        *v = (f64::from(*v) * (first + second)) as f32;
    }
    strike(&mut out, rate, r, 0.0, 210.0, 0.24, &[(1.0, 0.015, 1.0), (2.7, 0.01, 0.6)], SPREAD);
    finish(out, 0.7, rate, 0.1)
}

/// Old drum brakes on a heavy vehicle, groaning as it stops.
pub fn brake_groan(rate: f64) -> Vec<f32> {
    let r = &Random::new(260);
    let mut out = silence(1.5, rate);
    let n = out.len();
    let grit = filter_loop(noise(n, r), rate, &[(Band, 60.0, 0.8)]);
    let mut angle = 0.0f64;
    for i in 0..n {
        let t = i as f64 / n as f64;
        angle += (TAU * (1190.0 - 170.0 * t * t + f64::from(grit[i]) * 260.0)) / rate;
        let tone = angle.sin() + 0.4 * (2.0 * angle + 1.0).sin() + 0.16 * (3.0 * angle).sin();
        out[i] = (tone * (PI * t.powf(0.8)).sin().max(0.0).powf(1.5) * (0.8 + 0.2 * (t * 190.0).sin())) as f32;
    }
    finish(out, 0.5, rate, 0.08)
}

/// Two notes of an electric horn, as a loop that lasts for as long as the button is held. A steel disc buzzes against its
/// stop, which gives a hard edge full of high harmonics, and the trumpet favours those around 2 to 3 kHz.
pub fn horn(rate: f64, notes: &[f64], bright: f64) -> Vec<f32> {
    let n = round(rate * 0.5) as usize;
    let mut out = vec![0.0f32; n];
    for (which, &note) in notes.iter().enumerate() {
        let cycles = round((note * n as f64) / rate);
        let top = ((rate * 0.42) / note).floor().min(26.0) as usize;
        for h in 1..=top {
            let h = h as f64;
            let f = h * note;
            let shape = (1.0 / h.powf(0.55)) * (0.32 + bright * (-((f / 2500.0).log2() / 0.75).powi(2)).exp()) / (1.0 + (f / 6500.0).powi(4));
            let phase = h * h * 0.7 + which as f64;
            for (i, v) in out.iter_mut().enumerate() {
                *v = (f64::from(*v) + shape * ((TAU * h * cycles * i as f64) / n as f64 + phase).sin()) as f32;
            }
        }
    }
    let high = peak(&out);
    for v in &mut out {
        *v = (f64::from(*v) * (0.75 / high)) as f32;
    }
    out
}

/// The pressure horn of a painted lorry, which plays a run of notes rather than one. The tunes are made up.
/// Each note is a number of semitones and of beats.
pub fn musical_horn(rate: f64, tune: &[(f64, f64)], beat: f64) -> Vec<f32> {
    let total = tune.iter().map(|&(_, beats)| beats).sum::<f64>() * beat + 0.18;
    let mut out = silence(total, rate);
    let mut at = 0.0;
    for &(semitone, beats) in tune {
        let f = 392.0 * 2f64.powf(semitone / 12.0);
        let span = beats * beat;
        let start = round(at * rate) as usize;
        let count = round((span + 0.03) * rate);
        for (mistuned, gain) in [(1.0, 1.0), (1.006, 0.6), (1.498, 0.42)] {
            for h in 1..=12 {
                let h = f64::from(h);
                if f * h * mistuned >= rate * 0.42 {
                    break;
                }
                let g = (gain / h.powf(0.6)) * (0.4 + (-(((f * h) / 2100.0).log2() / 0.8).powi(2)).exp());
                let step = (TAU * f * h * mistuned) / rate;
                for (i, v) in out.iter_mut().skip(start).take(count as usize).enumerate() {
                    let i = i as f64;
                    let envelope = (i / (0.012 * rate)).min((count - i) / (0.022 * rate)).min(1.0);
                    // Air pressure sags and recovers a little with each note.
                    *v = (f64::from(*v) + (step * i * (1.0 + 0.012 * (-i / (0.02 * rate)).exp()) + h).sin() * g * envelope) as f32;
                }
            }
        }
        at += span;
    }
    finish(out, 0.75, rate, 0.03)
}

/// A bronze temple bell. Pairs of close partials make it beat slowly as it fades.
pub fn temple_bell(rate: f64) -> Vec<f32> {
    let r = &Random::new(300);
    let mut out = silence(7.0, rate);
    strike(
        &mut out, rate, r, 0.0, 432.0, 1.0,
        &[
            (0.5, 1.5, 0.5), (0.502, 1.45, 0.35), (1.0, 1.35, 1.0), (1.004, 1.3, 0.7), (1.19, 0.85, 0.75), (1.5, 0.6, 0.35), (2.0, 0.75, 0.75), (2.012, 0.7, 0.4),
            (2.52, 0.4, 0.42), (3.01, 0.34, 0.4), (4.17, 0.22, 0.3), (5.43, 0.14, 0.24), (6.79, 0.09, 0.18), (8.2, 0.05, 0.14),
        ],
        0.0008,
    );
    burst(&mut out, rate, r, 0.0, 3400.0, 0.6, 0.004, 0.5, SUDDEN);
    finish(out, 0.7, rate, 0.6)
}

/// The flat clonk of a bell beaten out of sheet iron, rung a few times by a grazing cow.
pub fn cow_bell(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(310 + take);
    let mut out = silence(2.4, rate);
    let base = [560.0, 690.0][take as usize % 2];
    let mut at = 0.0;
    for _ in 0..5 + take {
        strike(&mut out, rate, r, at, base, 0.4 + 0.6 * r.next(), &[(1.0, 0.09, 1.0), (1.51, 0.075, 0.8), (2.43, 0.045, 0.55), (3.6, 0.03, 0.4), (5.2, 0.016, 0.3)], 0.006);
        at += r.between(0.14, 0.52);
    }
    finish(out, 0.55, rate, 0.12)
}

/// A pressure cooker letting off steam behind the counter.
pub fn cooker(rate: f64) -> Vec<f32> {
    let r = &Random::new(320);
    let mut out = silence(2.9, rate);
    let steam = filter_loop(noise(out.len(), r), rate, &[(Band, 3600.0, 0.7)]);
    let mut angle = 0.0f64;
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let steam = f64::from(steam[i]);
        let blow = (t / 0.35).min(1.0).powi(2) * if t < 2.1 { 1.0 } else { (-(t - 2.1) / 0.16).exp() };
        angle += (TAU * (2380.0 + 190.0 * (t / 0.5).min(1.0) + 26.0 * (t * 71.0).sin() + steam * 260.0)) / rate;
        *v = (blow * (angle.sin() * 0.42 + (2.0 * angle).sin() * 0.1 + steam * 1.1)) as f32;
    }
    finish(out, 0.55, rate, 0.1)
}

/// Two plucked notes for a gate passed, more for the finish. Warm and short, so that it sits behind the engine.
pub fn chime(rate: f64, notes: &[f64], gap: f64) -> Vec<f32> {
    let r = &Random::new(330 + notes.len() as u64);
    let mut out = silence(notes.len() as f64 * gap + 1.1, rate);
    for (n, semitone) in notes.iter().enumerate() {
        strike(&mut out, rate, r, n as f64 * gap, 523.25 * 2f64.powf(semitone / 12.0), 0.7, &[(1.0, 0.24, 1.0), (2.002, 0.12, 0.32), (3.99, 0.06, 0.26), (9.2, 0.012, 0.12)], 0.0005);
    }
    finish(out, 0.5, rate, 0.2)
}

/// A concrete tube, for the left and the right ear: walls close by, long and hollow, and dull at the top.
pub fn tunnel_echo(rate: f64) -> [Vec<f32>; 2] {
    let r = &Random::new(400);
    even([(), ()].map(|()| {
        let mut out = silence(2.6, rate);
        let mut low = Filter::new(Low, 420.0, 0.6, rate);
        let mut mid = Filter::new(Band, 900.0, 0.5, rate);
        let mut high = Filter::new(Band, 2900.0, 0.5, rate);
        for (i, v) in out.iter_mut().enumerate() {
            let t = i as f64 / rate;
            let w = r.normal() * (t / 0.004).min(1.0);
            *v = (low.run(w) * 1.5 * (-t / 0.42).exp() + mid.run(w) * (-t / 0.3).exp() + high.run(w) * 0.8 * (-t / 0.13).exp()) as f32;
        }
        // The nearest walls answer first, and the two long ones flutter.
        for n in 1..9 {
            let v = &mut out[round((0.0265 * f64::from(n) + r.next() * 0.002) * rate) as usize];
            *v = (f64::from(*v) + 5.0 * 0.66f64.powi(n) * if n % 2 == 1 { 1.0 } else { -1.0 }) as f32;
        }
        out
    }))
}

/// Open mountains: next to nothing at first, then a few late, soft answers from the far slopes.
pub fn valley_echo(rate: f64) -> [Vec<f32>; 2] {
    let r = &Random::new(410);
    let slopes: [(f64, f64, f64); 9] = std::array::from_fn(|_| (r.ratio(0.09, 1.5), r.next(), r.between(0.02, 0.09)));
    even([0.0, 1.0].map(|ear| {
        let mut out = silence(3.1, rate);
        let mut low = Filter::new(Low, 750.0, 0.6, rate);
        let mut mid = Filter::new(Band, 1700.0, 0.5, rate);
        for (i, v) in out.iter_mut().enumerate() {
            let t = i as f64 / rate;
            let mut a = 0.2 * (t / 0.05).min(1.0) * (-t / 0.5).exp();
            for (at, side, width) in slopes {
                let x = (t - at) / width;
                if x > 0.0 {
                    a += 1.1 * (0.35 + 0.65 * if ear == 0.0 { 1.0 - side } else { side }) * x * (1.0 - x).exp() * (-at / 0.75).exp();
                }
            }
            let w = r.normal();
            *v = ((low.run(w) + mid.run(w) * 0.55 * (-t / 0.5).exp()) * a) as f32;
        }
        out
    }))
}

/// Scales both ears together so that the echo of a steady noise is as loud as the noise.
fn even(mut ears: [Vec<f32>; 2]) -> [Vec<f32>; 2] {
    let energy: f64 = ears.iter().flatten().map(|&v| f64::from(v) * f64::from(v)).sum();
    let k = 1.0 / (energy / 2.0).sqrt();
    for v in ears.iter_mut().flatten() {
        *v = (f64::from(*v) * k) as f32;
    }
    ears
}
