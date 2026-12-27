//! The animals of the road to Himachal: flocks, herds, dogs, monkeys, and the birds that the valley does not have.

use super::dsp::{finish, Filter, FilterKind, ring, round, silence, Random, Ring, RING, TAU};
use super::voices::{speak, Formant, Say, Throat};
use super::wildlife::{sing, Voice};

/// A sound to be played once does not go round.
const ONCE: bool = false;

/// Sheep bleat with a tremble of about nine beats a second, and each has a pitch of its own. Every fourth is a lamb.
pub fn sheep(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(700 + take);
    let lamb = take % 4 == 3;
    let f = if lamb { r.between(400.0, 450.0) } else { [178.0, 224.0, 262.0][take as usize % 4] * r.between(0.97, 1.03) };
    let k = if lamb { 1.28 } else { r.between(0.94, 1.05) };
    let span = if lamb { 0.62 } else { r.between(0.8, 1.15) };
    let mut out = silence(span + 0.05, rate);
    let line = [(0.0, f * 0.88, 0.0, 0.0), (0.05, f * 0.96, 0.5, 0.1), (0.13, f * 1.05, 1.0, 1.0), (span * 0.6, f, 0.85, 1.0), (span * 0.88, f * 0.93, 0.5, 0.8), (span, f * 0.86, 0.0, 0.5)];
    speak(&mut out, rate, r, 0.0, &line, 1.0, Throat {
        open: &[(700.0 * k, 4.5, 1.0), (1620.0 * k, 6.0, 0.85), (2700.0 * k, 7.0, 0.5), (3700.0 * k, 7.0, 0.22)],
        shut: Some(&[(290.0 * k, 3.0, 0.9), (1150.0 * k, 5.0, 0.2)]),
        tremble: Some((r.between(8.2, 10.5), 0.72, 0.035)), grit: 0.22, breath: 0.22,
    }, ONCE);
    finish(out, 0.6, rate, 0.04)
}

/// Goats bleat higher and faster, and more like somebody laughing.
pub fn goat(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(720 + take);
    let f = [285.0, 340.0, 405.0][take as usize % 3];
    let span = r.between(0.55, 0.9);
    let mut out = silence(span + 0.05, rate);
    let line = [(0.0, f * 0.8, 0.0, 0.3), (0.04, f, 1.0, 1.0), (span * 0.45, f * 1.06, 0.9, 1.0), (span * 0.8, f * 0.92, 0.5, 1.0), (span, f * 0.78, 0.0, 0.7)];
    speak(&mut out, rate, r, 0.0, &line, 1.0, Throat {
        open: &[(860.0, 4.5, 1.0), (1950.0, 6.0, 0.95), (3050.0, 7.0, 0.6), (4100.0, 7.0, 0.25)],
        shut: Some(&[(340.0, 3.0, 0.8), (1400.0, 5.0, 0.25)]),
        tremble: Some((r.between(15.0, 19.0), 0.8, 0.05)), grit: 0.4, breath: 0.35,
    }, ONCE);
    finish(out, 0.6, rate, 0.04)
}

/// A cow lowing: it starts behind closed lips, opens and sinks again.
pub fn cow(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(740 + take);
    let (f, span) = [(96.0, 2.1), (118.0, 1.6)][take as usize % 2];
    let mut out = silence(span + 0.1, rate);
    let line = [
        (0.0, f * 0.9, 0.0, 0.0), (0.14, f, 0.45, 0.0), (span * 0.3, f * 1.16, 0.75, 0.25), (span * 0.48, f * 1.48, 1.0, 1.0), (span * 0.78, f * 1.36, 0.85, 1.0), (span, f * 0.98, 0.0, 0.35),
    ];
    speak(&mut out, rate, r, 0.0, &line, 1.0, Throat {
        open: &[(430.0, 3.5, 1.0), (930.0, 4.5, 0.75), (2150.0, 5.0, 0.3), (3000.0, 5.0, 0.12)],
        shut: Some(&[(210.0, 2.0, 1.0), (760.0, 4.0, 0.22), (1700.0, 4.0, 0.06)]),
        tremble: Some((5.2, 0.1, 0.008)), grit: 0.16, breath: 0.12,
    }, ONCE);
    finish(out, 0.65, rate, 0.08)
}

/// Yaks do not low. They grunt, two or three times, deep in the chest.
pub fn yak(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(760 + take);
    let mut out = silence(1.25 + take as f64 * 0.45, rate);
    for n in 0..2 + take {
        let f = r.between(62.0, 78.0);
        let at = n as f64 * r.between(0.48, 0.56);
        let line = plain([(0.0, f * 0.85, 0.0), (0.045, f * 1.15, 1.0), (0.17, f, 0.8), (0.36, f * 0.68, 0.0)]);
        speak(&mut out, rate, r, at, &line, r.between(0.7, 1.0), Throat {
            open: &[(215.0, 2.2, 1.0), (560.0, 3.5, 0.85), (1180.0, 4.0, 0.5), (2300.0, 4.0, 0.22)], grit: 0.6, breath: 0.75, ..Throat::default()
        }, ONCE);
    }
    finish(out, 0.65, rate, 0.05)
}

/// A line for a mouth that stays as it is.
fn plain<const N: usize>(line: [(f64, f64, f64); N]) -> [Say; N] {
    line.map(|(t, f, a)| (t, f, a, 1.0))
}

/// A mule braying: a wheeze on the breath in, a rasp on the breath out, over and over until it runs down.
pub fn mule(rate: f64) -> Vec<f32> {
    let r = &Random::new(780);
    let mut out = silence(3.5, rate);
    let mut at = 0.0;
    for g in [0.7, 1.0, 0.9, 0.55] {
        speak(&mut out, rate, r, at, &plain([(0.0, 560.0, 0.0), (0.06, 690.0, 0.75), (0.24, 760.0, 0.8), (0.34, 640.0, 0.0)]), g, Throat {
            open: &[(1050.0, 4.0, 0.8), (2050.0, 5.0, 1.0), (3300.0, 5.0, 0.6)], grit: 0.25, breath: 1.3, ..Throat::default()
        }, ONCE);
        at += 0.37;
        speak(&mut out, rate, r, at, &plain([(0.0, 300.0, 0.0), (0.05, 285.0, 1.0), (0.28, 235.0, 0.9), (0.44, 180.0, 0.0)]), g, Throat {
            open: &[(590.0, 3.5, 1.0), (1240.0, 4.5, 0.85), (2500.0, 5.0, 0.5), (3500.0, 5.0, 0.2)], grit: 0.55, breath: 0.4, ..Throat::default()
        }, ONCE);
        at += 0.47;
    }
    finish(out, 0.65, rate, 0.05)
}

struct Dog<'a> {
    pitch: f64,
    open: &'a [Formant],
    grit: f64,
    breath: f64,
    /// Seconds that a bark lasts, and from one to the next.
    span: f64,
    gap: (f64, f64),
}

fn bark(rate: f64, seed: u64, count: u64, dog: Dog) -> Vec<f32> {
    let r = &Random::new(seed);
    let Dog { pitch, open, grit, breath, span, gap } = dog;
    let mut out = silence(count as f64 * gap.1 + span + 0.15, rate);
    let mut at = 0.0;
    for _ in 0..count {
        let f = pitch * r.between(0.94, 1.08);
        let line = plain([(0.0, f * 0.62, 0.0), (span * 0.13, f, 1.0), (span * 0.42, f * 0.94, 0.9), (span * 0.75, f * 0.66, 0.3), (span, f * 0.5, 0.0)]);
        speak(&mut out, rate, r, at, &line, r.between(0.7, 1.0), Throat { open, grit, breath, ..Throat::default() }, ONCE);
        at += r.between(gap.0, gap.1);
    }
    finish(out, 0.7, rate, 0.04)
}

/// A street dog: quick, sharp and rather high.
pub fn street_dog(rate: f64, take: u64) -> Vec<f32> {
    bark(rate, 800 + take, 3 + take, Dog {
        pitch: [560.0, 640.0][take as usize % 2], open: &[(920.0, 3.0, 1.0), (1750.0, 4.0, 0.9), (3050.0, 4.0, 0.55)], grit: 0.3, breath: 0.55, span: 0.17, gap: (0.24, 0.44),
    })
}

/// The heavy dog of a shepherd or a monastery: slower, and out of a chest twice the size.
pub fn shepherd_dog(rate: f64, take: u64) -> Vec<f32> {
    bark(rate, 820 + take, 2 + take, Dog {
        pitch: [232.0, 262.0][take as usize % 2], open: &[(510.0, 2.6, 1.0), (1080.0, 3.5, 0.85), (2250.0, 4.0, 0.4)], grit: 0.45, breath: 0.6, span: 0.27, gap: (0.46, 0.78),
    })
}

/// Macaques: a clear coo to keep in touch, or a burst of harsh chatter.
pub fn monkey(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(840 + take);
    let mut out = silence(if take == 0 { 1.15 } else { 1.05 }, rate);
    if take == 0 {
        for at in [0.0, 0.56] {
            let line = plain([(0.0, 470.0, 0.0), (0.05, 540.0, 0.8), (0.2, r.between(640.0, 720.0), 1.0), (0.42, 510.0, 0.0)]);
            speak(&mut out, rate, r, at, &line, 1.0, Throat { open: &[(880.0, 2.5, 1.0), (2050.0, 4.0, 0.5), (3400.0, 4.0, 0.2)], grit: 0.08, breath: 0.1, ..Throat::default() }, ONCE);
        }
    } else {
        let mut at = 0.0;
        for _ in 0..7 {
            let line = plain([(0.0, 700.0, 0.0), (0.012, r.between(780.0, 980.0), 1.0), (0.05, 720.0, 0.7), (0.075, 560.0, 0.0)]);
            speak(&mut out, rate, r, at, &line, r.between(0.6, 1.0), Throat { open: &[(1300.0, 2.5, 1.0), (2600.0, 3.5, 1.0), (4300.0, 4.0, 0.6)], grit: 0.7, breath: 1.2, ..Throat::default() }, ONCE);
            at += r.between(0.09, 0.15);
        }
    }
    finish(out, 0.6, rate, 0.03)
}

/// A cock crowing: three short notes, then one that is held and falls away.
pub fn rooster(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(860 + take);
    let k = [1.0, 1.13][take as usize % 2];
    let mut out = silence(2.25, rate);
    let throat = Throat { open: &[(960.0, 2.5, 1.0), (1850.0, 3.5, 1.0), (3000.0, 4.0, 0.75)], grit: 0.12, breath: 0.14, ..Throat::default() };
    let notes: [(f64, &[(f64, f64, f64)]); 4] = [
        (0.0, &[(0.0, 430.0, 0.0), (0.03, 560.0, 0.7), (0.11, 600.0, 0.8), (0.16, 520.0, 0.0)]),
        (0.2, &[(0.0, 560.0, 0.0), (0.025, 640.0, 0.75), (0.09, 640.0, 0.75), (0.13, 560.0, 0.0)]),
        (0.36, &[(0.0, 640.0, 0.0), (0.05, 800.0, 0.95), (0.2, 850.0, 1.0), (0.3, 760.0, 0.35)]),
        (0.65, &[(0.0, 760.0, 0.35), (0.07, 900.0, 1.0), (0.45, 850.0, 0.9), (0.95, 640.0, 0.55), (1.3, 430.0, 0.0)]),
    ];
    for (at, line) in notes {
        let line: Vec<Say> = line.iter().map(|&(t, f, a)| (t, f * k, a, 1.0)).collect();
        speak(&mut out, rate, r, at * r.between(0.98, 1.04), &line, 1.0, throat, ONCE);
    }
    finish(out, 0.6, rate, 0.05)
}

/// The koel of the plains: the same rising call again and again, each time higher and more urgent.
pub fn koel(rate: f64) -> Vec<f32> {
    let r = &Random::new(880);
    let mut out = silence(6.6, rate);
    for n in 0..8 {
        let f = 640.0 * 1.075f64.powi(n);
        let n = f64::from(n);
        let line = [(0.0, f * 0.92, 0.0), (0.05, f, 0.5), (0.16, f * 1.08, 0.6), (0.32, f * 1.62, 1.0), (0.46, f * 1.5, 0.75), (0.56, f * 1.22, 0.0)];
        sing(&mut out, rate, r, n * 0.8, &line, 0.35 + 0.65 * (n / 7.0), Voice { harmonics: &[1.0, 0.22, 0.08], rough: Some((44.0, 0.06)), ..Voice::default() });
    }
    finish(out, 0.55, rate, 0.05)
}

/// Ring-necked parakeets screeching as they fly over.
pub fn parakeet(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(890 + take);
    let count = 3 + take * 2;
    let mut out = silence(count as f64 * 0.3 + 0.3, rate);
    let mut at = 0.0;
    for _ in 0..count {
        let f = r.between(1500.0, 1720.0);
        let line = [(0.0, f * 0.86, 0.0), (0.02, f * 1.12, 1.0), (0.08, f * 1.2, 0.9), (0.15, f * 0.9, 0.0)];
        sing(&mut out, rate, r, at, &line, r.between(0.6, 1.0), Voice { harmonics: &[0.45, 1.0, 0.8, 0.45, 0.2], shake: Some((96.0, 0.04)), rough: Some((104.0, 0.5)), breath: 0.3 });
        at += r.between(0.2, 0.31);
    }
    finish(out, 0.5, rate, 0.04)
}

/// Choughs over the cliffs of Spiti: a wild, falling cry with a buzz in it.
pub fn chough(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(900 + take);
    let count = 2 + take;
    let mut out = silence(count as f64 * 0.52 + 0.5, rate);
    let mut at = 0.0;
    for _ in 0..count {
        let f = r.between(2750.0, 3200.0);
        let line = [(0.0, f * 0.9, 0.0), (0.025, f, 1.0), (0.12, f * 0.86, 0.9), (0.3, f * 0.6, 0.5), (0.4, f * 0.52, 0.0)];
        sing(&mut out, rate, r, at, &line, r.between(0.65, 1.0), Voice { harmonics: &[1.0, 0.55, 0.25], shake: Some((58.0, 0.02)), rough: Some((66.0, 0.42)), breath: 0.12 });
        at += r.between(0.36, 0.52);
    }
    finish(out, 0.5, rate, 0.04)
}

/// A little owl of the woods at night: soft, round notes on one pitch.
pub fn owl(rate: f64) -> Vec<f32> {
    let r = &Random::new(910);
    let mut out = silence(4.2, rate);
    for n in 0..4 {
        let line = [(0.0, 760.0, 0.0), (0.05, 830.0, 0.9), (0.16, 810.0, 1.0), (0.3, 730.0, 0.0)];
        sing(&mut out, rate, r, f64::from(n) * 1.02, &line, if n == 0 { 0.6 } else { 1.0 }, Voice { harmonics: &[1.0, 0.1, 0.03], ..Voice::default() });
    }
    finish(out, 0.45, rate, 0.05)
}

/// Sparrows quarrelling in a hedge or under a roof, as a loop.
pub fn sparrows(rate: f64) -> Vec<f32> {
    let r = &Random::new(920);
    let mut out = silence(6.3, rate);
    for _ in 0..7 {
        let f = r.between(3000.0, 4300.0);
        let g = 0.2 + 0.8 * r.next().powi(2);
        let mut at = r.next() * 0.8;
        while at < 6.1 {
            let k = r.between(0.93, 1.07);
            let line = [(0.0, f * k * 0.9, 0.0), (0.012, f * k * 1.18, 1.0), (0.045, f * k, 0.7), (0.085, f * k * 0.82, 0.0)];
            sing(&mut out, rate, r, at, &line, g * r.between(0.5, 1.0), Voice { harmonics: &[1.0, 0.35, 0.1], shake: Some((70.0, 0.02)), ..Voice::default() });
            at += if r.next() < 0.3 { r.between(0.5, 1.4) } else { r.between(0.14, 0.34) };
        }
    }
    finish(out, 0.4, rate, 0.02)
}

/// Tree crickets of a warm night trill without a pause, each on its own note, with ticking bush-crickets above them.
pub fn night_insects(rate: f64) -> Vec<f32> {
    let r = &Random::new(930);
    let mut out = silence(7.3, rate);
    let n = out.len() as f64;
    for _ in 0..5 {
        let cycles = round(r.between(2650.0, 3850.0) * 7.3);
        let pulses = round(r.between(38.0, 57.0) * 7.3);
        let swells = 1.0 + (r.next() * 4.0).floor();
        let (phase, loud) = (r.next() * 6.28, 0.3 + 0.7 * r.next());
        for (i, v) in out.iter_mut().enumerate() {
            let t = (TAU * i as f64) / n;
            let pulse = 0.5 + 0.5 * (pulses * t).sin();
            *v = (f64::from(*v) + (cycles * t).sin() * pulse * pulse * loud * (0.62 + 0.38 * (swells * t + phase).sin())) as f32;
        }
    }
    for _ in 0..3 {
        let (f, count, start) = (r.between(6900.0, 8300.0), round(r.between(1.1, 1.9) * 7.3), r.next() * 7.0);
        for c in 0..count as usize {
            for p in 0..4 {
                ring(&mut out, rate, start + (c as f64 * 7.3) / count + f64::from(p) * 0.026, f, 0.0032, 0.75, Ring { attack: 0.0015, ..RING });
            }
        }
    }
    even(out)
}

/// Field crickets of the plains: short chirps of three or four beats near 4.7 kHz, two or three times a second.
pub fn field_crickets(rate: f64) -> Vec<f32> {
    let r = &Random::new(940);
    let mut out = silence(6.7, rate);
    for who in 0..7 {
        let f = r.between(4350.0, 5100.0);
        let chirps = round(r.between(2.1, 3.0) * 6.7);
        let (start, loud, beats) = (r.next() * 6.7, 0.2 + 0.8 * r.next().powi(2), 3 + who % 2);
        for c in 0..chirps as usize {
            if r.next() < 0.06 {
                continue;
            }
            for p in 0..beats {
                let p = f64::from(p);
                let at = start + ((c as f64 + (r.next() - 0.5) * 0.08) * 6.7) / chirps + p * 0.037;
                ring(&mut out, rate, at, f * (1.0 - p * 0.004), 0.0062, loud * (0.7 + 0.1 * p), Ring { attack: 0.006, ..RING });
            }
        }
    }
    even(out)
}

/// Insects are pure tones that must not be rounded off, so this only scales them.
fn even(mut out: Vec<f32>) -> Vec<f32> {
    let k = 0.06 / super::dsp::rms(&out);
    for v in &mut out {
        *v = (f64::from(*v) * k) as f32;
    }
    out
}

/// A flock takes off: many small wings that clap and whirr, close together at first and then fewer.
pub fn wings(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(760 + take);
    let mut out = silence(1.5, rate);
    let mut soft = Filter::new(FilterKind::Band, 900.0, 0.6, rate);
    let mut air = Filter::new(FilterKind::Band, 2700.0, 0.7, rate);
    let mut swish = vec![0.0f64; out.len()];
    for _ in 0..9 {
        // Each one beats at its own pace, and is gone within a second.
        let (mut at, pace, g) = (r.between(0.0, 0.32), r.between(0.075, 0.11), r.between(0.4, 1.0));
        let end = at + r.between(0.5, 1.0);
        let begun = at;
        while at < end {
            let fade = 1.0 - (at - begun) / (end - begun);
            let first = (at * rate) as usize;
            let long = (0.034 * rate) as usize;
            for (i, v) in swish.iter_mut().skip(first).take(long).enumerate() {
                let t = i as f64 / long as f64;
                *v += g * fade * (t * std::f64::consts::PI).sin().powi(2) * (1.0 - 0.5 * t);
            }
            at += pace * r.between(0.93, 1.07);
        }
    }
    for (v, s) in out.iter_mut().zip(swish) {
        let n = r.next() * 2.0 - 1.0;
        *v = ((soft.run(n) * 1.3 + air.run(n) * 0.6) * s) as f32;
    }
    finish(out, 0.5, rate, 0.05)
}
