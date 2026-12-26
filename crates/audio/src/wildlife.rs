//! Voices: the birds of a Himalayan forest, and someone playing a flute.

use std::f64::consts::PI;

use super::dsp::{filter_loop, finish, noise, round, silence, Filter, FilterKind::Band, Random, TAU};

/// Time in seconds, pitch in hertz and loudness. A voice glides from each point to the next.
pub type Point = (f64, f64, f64);

#[derive(Clone, Copy, Default)]
pub struct Voice<'a> {
    /// Strength of each harmonic, starting with the first.
    pub harmonics: &'a [f64],
    /// Fast wavering in pitch: hertz and depth as a fraction.
    pub shake: Option<(f64, f64)>,
    /// Roughness: how fast and how deeply the loudness flutters.
    pub rough: Option<(f64, f64)>,
    pub breath: f64,
}

/// Sings a line. Pitch moves by ratio and along a smooth curve, as a throat does.
#[allow(clippy::too_many_arguments)]
pub fn sing(out: &mut [f32], rate: f64, r: &Random, at: f64, points: &[Point], gain: f64, voice: Voice) {
    let (first, last) = (points[0], points[points.len() - 1]);
    let start = round(at * rate) as usize;
    let count = round((last.0 - first.0) * rate) as usize;
    let mut air = Filter::new(Band, first.1, 3.0, rate);
    let mut k = 0;
    let mut angle = 0.0f64;
    let mut flutter = r.next() * 6.0;
    for (i, out) in out.iter_mut().skip(start).take(count).enumerate() {
        let t = first.0 + i as f64 / rate;
        while k < points.len() - 2 && t >= points[k + 1].0 {
            k += 1;
        }
        let (a, b) = (points[k], points[k + 1]);
        let u = ((t - a.0) / (b.0 - a.0).max(1e-6)).min(1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let mut f = a.1 * (b.1 / a.1).powf(s);
        if let Some((pace, depth)) = voice.shake {
            f *= 1.0 + depth * (TAU * pace * t).sin();
        }
        angle += (TAU * f) / rate;
        let mut loud = a.2 + (b.2 - a.2) * s;
        if let Some((pace, depth)) = voice.rough {
            flutter += (TAU * pace * (0.85 + 0.3 * r.next())) / rate;
            loud *= 1.0 - depth * (0.5 + 0.5 * flutter.sin());
        }
        let mut v = 0.0;
        for (n, h) in voice.harmonics.iter().enumerate() {
            let n = n as f64;
            if f * (n + 1.0) < rate * 0.45 {
                v += h * (angle * (n + 1.0) + n).sin();
            }
        }
        if voice.breath > 0.0 {
            v += air.run(r.next() * 2.0 - 1.0) * voice.breath;
        }
        *out = (f64::from(*out) + v * loud * gain) as f32;
    }
}

/// A great barbet, whose two mournful notes go on and on across the hillside.
pub fn barbet(rate: f64) -> Vec<f32> {
    let r = &Random::new(500);
    let mut out = silence(6.4, rate);
    for n in 0..6 {
        let n = f64::from(n);
        let g = 0.6 + 0.4 * (n / 2.0).min(1.0);
        let line = [(0.0, 1180.0, 0.0), (0.05, 1310.0, 0.7), (0.2, 1530.0, 1.0), (0.33, 1490.0, 0.8), (0.42, 1240.0, 0.5), (0.62, 1160.0, 0.62), (0.74, 1120.0, 0.0)];
        sing(&mut out, rate, r, n * 1.02 + r.next() * 0.03, &line, g, Voice { harmonics: &[1.0, 0.2, 0.07], rough: Some((38.0, 0.12)), ..Voice::default() });
    }
    finish(out, 0.6, rate, 0.05)
}

/// The four notes of an Indian cuckoo.
pub fn cuckoo(rate: f64) -> Vec<f32> {
    let r = &Random::new(510);
    let mut out = silence(5.6, rate);
    for n in 0..3 {
        for (at, f, span) in [(0.0, 910.0, 0.17), (0.27, 880.0, 0.17), (0.54, 745.0, 0.16), (0.86, 655.0, 0.26)] {
            let line = [(0.0, f * 0.97, 0.0), (0.03, f, 1.0), (span * 0.7, f * 0.99, 0.85), (span, f * 0.94, 0.0)];
            sing(&mut out, rate, r, f64::from(n) * 1.85 + at, &line, 0.9, Voice { harmonics: &[1.0, 0.12, 0.04], ..Voice::default() });
        }
    }
    finish(out, 0.55, rate, 0.05)
}

/// A blue whistling thrush by the stream: clear, wandering and nearly human.
pub fn thrush(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(520 + take);
    let mut out = silence(5.5, rate);
    let mut at = 0.0;
    let mut f = r.between(2100.0, 2700.0);
    while at < 4.7 {
        let span = r.between(0.09, 0.36);
        let leap: f64 = [-7.0, -5.0, -3.0, 2.0, 3.0, 5.0, 7.0][r.below(7)];
        let to = (f * 2f64.powf(leap / 12.0)).clamp(1500.0, 4300.0);
        let trill = r.next() < 0.28;
        let line = [(0.0, f, 0.0), (0.018, f * 1.01, 1.0), (span * 0.55, (f + to) / 2.0, 0.85), (span, to, 0.0)];
        sing(&mut out, rate, r, at, &line, r.between(0.5, 1.0), Voice { harmonics: &[1.0, 0.06, 0.02], shake: Some(if trill { (34.0, 0.045) } else { (6.0, 0.006) }), ..Voice::default() });
        at += span + if r.next() < 0.2 { r.between(0.18, 0.5) } else { r.between(0.02, 0.09) };
        f = to;
    }
    finish(out, 0.5, rate, 0.05)
}

/// Tits and warblers up in the branches.
pub fn chirps(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(540 + take);
    let mut out = silence(2.6, rate);
    let (high, low, pace, falling) = (r.between(4600.0, 6200.0), r.between(3300.0, 4300.0), r.between(0.085, 0.17), r.next() < 0.5);
    let count = 4 + (r.next() * 7.0) as usize;
    let (a, b) = if falling { (high, low) } else { (low, high) };
    for n in 0..count {
        let g = 0.55 + 0.45 * ((PI * (n + 1) as f64) / (count + 1) as f64).sin();
        let line = [(0.0, a, 0.0), (0.008, a, 1.0), (0.035, b, 0.8), (0.055, b * 0.96, 0.0)];
        sing(&mut out, rate, r, n as f64 * pace * (1.0 + (n % 2) as f64 * 0.35), &line, g, Voice { harmonics: &[1.0, 0.08], ..Voice::default() });
    }
    finish(out, 0.4, rate, 0.03)
}

/// Crows round the village. A caw is a buzz through a hard, nasal throat.
pub fn crow(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(560 + take);
    let caws = 2 + take % 3;
    let mut out = silence(caws as f64 * 0.52 + 0.3, rate);
    for n in 0..caws {
        let f = r.between(440.0, 500.0);
        let span = r.between(0.24, 0.34);
        let line = [(0.0, f * 0.86, 0.0), (0.03, f, 1.0), (span * 0.7, f * 0.97, 0.85), (span, f * 0.8, 0.0)];
        let voice = Voice { harmonics: &[0.25, 0.5, 1.0, 0.95, 0.6, 0.42, 0.3, 0.2, 0.14, 0.09], shake: Some((71.0, 0.035)), rough: Some((88.0, 0.55)), breath: 1.6 };
        sing(&mut out, rate, r, n as f64 * r.between(0.44, 0.52), &line, 1.0, voice);
    }
    let mut throat = [Filter::new(Band, 1450.0, 1.1, rate), Filter::new(Band, 2600.0, 1.6, rate)];
    for v in &mut out {
        let x = f64::from(*v);
        *v = (throat[0].run(x) + 0.6 * throat[1].run(x)) as f32;
    }
    finish(out, 0.6, rate, 0.03)
}

/// A black kite overhead: one falling whistle that breaks into a whinny.
pub fn kite(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(580 + take);
    let mut out = silence(2.2, rate);
    let f = r.between(2500.0, 2850.0);
    let harmonics = &[1.0, 0.22, 0.08];
    let fall = [(0.0, f * 0.85, 0.0), (0.07, f * 1.08, 1.0), (0.42, f * 0.98, 0.9), (0.72, f * 0.86, 0.0)];
    sing(&mut out, rate, r, 0.0, &fall, 1.0, Voice { harmonics, shake: Some((9.0, 0.008)), ..Voice::default() });
    let whinny = [(0.0, f * 0.86, 0.0), (0.08, f * 0.87, 0.6), (0.3, f * 0.9, 0.85), (0.9, f * 0.76, 0.5), (1.25, f * 0.66, 0.0)];
    sing(&mut out, rate, r, 0.64, &whinny, 1.0, Voice { harmonics, shake: Some((13.0, 0.055)), rough: Some((13.0, 0.5)), ..Voice::default() });
    finish(out, 0.5, rate, 0.05)
}

/// Semitones above the drone, or a rest, and beats. A made-up air on the five notes that hill tunes favour.
const AIR: [(Option<f64>, f64); 33] = [
    (Some(7.0), 1.5), (Some(9.0), 0.5), (Some(12.0), 2.0), (Some(9.0), 0.5), (Some(7.0), 0.5), (Some(4.0), 1.0), (Some(7.0), 2.5), (None, 0.5),
    (Some(4.0), 1.0), (Some(2.0), 0.5), (Some(4.0), 0.5), (Some(7.0), 1.5), (Some(4.0), 0.5), (Some(2.0), 1.0), (Some(0.0), 2.5), (None, 1.0),
    (Some(12.0), 1.5), (Some(14.0), 0.5), (Some(16.0), 2.0), (Some(14.0), 0.5), (Some(12.0), 0.5), (Some(9.0), 1.0), (Some(12.0), 2.5), (None, 0.5),
    (Some(9.0), 0.75), (Some(7.0), 0.75), (Some(4.0), 0.5), (Some(7.0), 1.0), (Some(2.0), 1.0), (Some(4.0), 0.5), (Some(2.0), 0.5), (Some(0.0), 3.5), (None, 2.0),
];

/// Somebody at the dhaba with a bamboo flute. Notes slide into each other, and the breath can be heard.
pub fn flute(rate: f64) -> Vec<f32> {
    let r = &Random::new(600);
    let beat = 0.62;
    let mut out = silence(AIR.iter().map(|&(_, beats)| beats).sum::<f64>() * beat, rate);
    let breath = filter_loop(noise(out.len(), r), rate, &[(Band, 1500.0, 0.8)]);
    let mut from: Option<f64> = None;
    let mut at = 0.0;
    for (note, beats) in AIR {
        let span = beats * beat;
        let f = note.map(|note| 392.0 * 2f64.powf(note / 12.0));
        if let Some(f) = f {
            let slide = from.unwrap_or(f * 0.94);
            let start = round(at * rate) as usize;
            let count = round((span + 0.02) * rate) as usize;
            let mut angle = 0.0f64;
            for (i, (v, &breath)) in out.iter_mut().zip(&breath).skip(start).take(count).enumerate() {
                let t = i as f64 / rate;
                let glide = 1.0 - (-t / 0.045).exp();
                // Vibrato arrives late in a long note, and mostly as a swell of breath.
                let settle = ((t - 0.35) / 0.6).clamp(0.0, 1.0);
                let wave = (TAU * 4.9 * t).sin();
                angle += (TAU * slide * (f / slide).powf(glide) * (1.0 + 0.0045 * settle * wave)) / rate;
                let shape = (t / 0.07).min(1.0) * ((span + 0.02 - t) / 0.06).min(1.0) * (0.82 + 0.18 * ((PI * t) / span).sin()) * (1.0 + 0.12 * settle * wave);
                let chiff = (-t / 0.04).exp();
                let tone = angle.sin() + 0.34 * (2.0 * angle + 0.5).sin() + 0.13 * (3.0 * angle).sin() + 0.05 * (4.0 * angle).sin();
                *v = (f64::from(*v) + shape * (tone + f64::from(breath) * (0.16 + 0.5 * chiff))) as f32;
            }
        }
        from = f;
        at += span;
    }
    finish(out, 0.5, rate, 0.1)
}
