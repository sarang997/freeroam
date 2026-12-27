//! Weather, water, rock and people along the way from Delhi to Spiti.

use std::f64::consts::PI;

use super::dsp::{filter_loop, finish, level, mix, noise, pink_loop, ring, round, silence, soften, Filter, FilterKind::{Band, High, Low}, Random, Ring, Wander as Wandering, ONCE, RING, TAU};
use super::voices::{speak, Formant, Say, Throat};
use super::wildlife::{sing, Voice};

/// Slow wandering, worked out once at a few hundred places and joined up with straight lines.
struct Wander(Vec<f32>);

impl Wander {
    fn new(turns: f64, r: &Random) -> Self {
        let wave = Wandering::new(turns, r);
        let steps = (turns * 24.0).max(128.0);
        Self((0..steps as usize + 2).map(|i| wave.at(i as f64 / steps) as f32).collect())
    }

    #[inline]
    fn at(&self, t: f64) -> f64 {
        let at = t * (self.0.len() - 2) as f64;
        let k = at as usize;
        let (a, b) = (f64::from(self.0[k]), f64::from(self.0[k + 1]));
        a + (b - a) * (at - k as f64)
    }
}

/// A burst of filtered noise. It swells for `rise` seconds and dies away with `fall`.
#[allow(clippy::too_many_arguments)]
fn gust(out: &mut [f32], rate: f64, r: &Random, at: f64, frequency: f64, q: f64, rise: f64, fall: f64, gain: f64) {
    let mut filter = Filter::new(Band, frequency, q, rate);
    let start = round(at * rate) as usize;
    let count = round((rise + fall * 4.6) * rate) as usize;
    // The fall is a steady shrinking, so it needs no look at the exponential every time.
    let shrink = (-1.0 / (fall * rate)).exp();
    let mut dying = None;
    for (i, v) in out.iter_mut().skip(start).take(count).enumerate() {
        let t = i as f64 / rate;
        let shape = if t < rise {
            (t / rise).powi(2)
        } else {
            let now = dying.map_or_else(|| (-(t - rise) / fall).exp(), |was: f64| was * shrink);
            dying = Some(now);
            now
        };
        *v = (f64::from(*v) + filter.run(r.next() * 2.0 - 1.0) * gain * shape) as f32;
    }
}

/// Something hard and solid being hit. Bigger things ring lower and longer.
fn rock(out: &mut [f32], rate: f64, r: &Random, at: f64, f: f64, gain: f64) {
    let long = (400.0 / f).sqrt().min(1.6);
    for (k, d, g) in [(1.0, 0.026, 1.0), (1.72, 0.02, 0.8), (2.83, 0.013, 0.6), (4.6, 0.008, 0.45), (7.4, 0.005, 0.3)] {
        ring(out, rate, at, f * k * r.between(0.95, 1.05), d * long * r.between(0.8, 1.2), gain * g * r.between(0.6, 1.1), Ring { phase: r.next() * 6.28, attack: 0.0002, ..ONCE });
    }
    gust(out, rate, r, at, (f * 5.0).min(5200.0), 0.5, 0.0004, 0.008 * long, gain * 1.6);
}

// --- Weather ---

/// Rain on earth, leaves and tarmac: a hiss made of thousands of drops, with bigger ones that can be told apart.
pub fn rain_ground(rate: f64) -> Vec<f32> {
    let r = &Random::new(1000);
    let mut out = silence(5.3, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let bed = filter_loop(noise(n, r), rate, &[(Band, 5200.0, 0.4)]);
    let body = filter_loop(pink_loop(n, r), rate, &[(Band, 1500.0, 0.4)]);
    let swell = Wander::new(4.0, r);
    for i in 0..n {
        out[i] = ((f64::from(bed[i]) * 0.2 + f64::from(body[i]) * 0.16) * (1.0 + 0.1 * swell.at(i as f64 / n as f64))) as f32;
    }
    for _ in 0..9000 {
        ring(&mut out, rate, r.next() * seconds, r.ratio(1700.0, 9000.0), r.ratio(0.0004, 0.0016), 0.05 + 0.5 * r.next().powi(6), Ring { phase: r.next() * 6.28, ..RING });
    }
    // Drops that land in a puddle shut a bubble in, and that is what plinks.
    for _ in 0..420 {
        ring(&mut out, rate, r.next() * seconds, r.ratio(1300.0, 5200.0), r.ratio(0.002, 0.006), 0.22 * r.next().powi(2), Ring { bend: r.between(4.0, 26.0), attack: 0.0008, ..RING });
    }
    level(out, 0.12)
}

/// Rain on the roof of the truck. Every drop strikes a thin panel, which answers with a dull knock of its own.
pub fn rain_roof(rate: f64) -> Vec<f32> {
    let r = &Random::new(1010);
    let mut out = silence(4.7, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let panels: [(f64, f64); 7] = std::array::from_fn(|_| (r.ratio(190.0, 640.0), r.between(0.007, 0.015)));
    for _ in 0..1500 {
        let at = r.next() * seconds;
        let g = 0.08 + r.next().powi(4);
        let (f, rings) = panels[r.below(panels.len())];
        for (k, a) in [(1.0f64, 1.0), (1.58, 0.7), (2.44, 0.55), (3.9, 0.35)] {
            ring(&mut out, rate, at, f * k * r.between(0.96, 1.04), (rings / k.powf(0.6)) * r.between(0.8, 1.2), g * a * r.next(), Ring { phase: r.next() * 6.28, attack: 0.0003, ..RING });
        }
        ring(&mut out, rate, at, r.ratio(1900.0, 5400.0), 0.0009, g * 0.8, Ring { phase: r.next() * 6.28, ..RING });
    }
    mix(&mut out, &filter_loop(noise(n, r), rate, &[(Band, 2400.0, 0.4)]), 0.1);
    level(filter_loop(out, rate, &[(High, 130.0, 0.7)]), 0.12)
}

/// Tyres lifting water off a wet road: a bright, tearing hiss.
pub fn wet_road(rate: f64) -> Vec<f32> {
    let r = &Random::new(1020);
    let mut out = filter_loop(noise(round(3.4 * rate) as usize, r), rate, &[(Band, 4300.0, 0.45)]);
    let n = out.len();
    let tear = filter_loop(noise(n, r), rate, &[(Band, 1900.0, 0.6)]);
    let swell = Wander::new(8.0, r);
    let fine = Wander::new(90.0, r);
    for i in 0..n {
        let t = i as f64 / n as f64;
        out[i] = ((f64::from(out[i]) + f64::from(tear[i]) * 0.55) * (1.0 + 0.14 * swell.at(t) + 0.16 * fine.at(t))) as f32;
    }
    for _ in 0..2600 {
        ring(&mut out, rate, r.next() * 3.4, r.ratio(2200.0, 8200.0), 0.0007, 0.6 * r.next().powi(4), Ring { phase: r.next() * 6.28, ..RING });
    }
    level(out, 0.13)
}

/// A gale over a pass. It roars low down, and howls where it is squeezed between the rocks.
pub fn gale(rate: f64) -> Vec<f32> {
    let r = &Random::new(1030);
    let n = round(10.7 * rate) as usize;
    let mut out = filter_loop(pink_loop(n, r), rate, &[(Band, 150.0, 0.45)]);
    let gusts = Wander::new(5.0, r);
    for (i, v) in out.iter_mut().enumerate() {
        *v = (f64::from(*v) * (1.0 + 0.35 * gusts.at(i as f64 / n as f64))) as f32;
    }
    for (f, turns, g) in [(265.0, 5.0, 1.5), (345.0, 7.0, 1.5), (450.0, 6.0, 1.35), (590.0, 8.0, 1.0), (770.0, 9.0, 0.6)] {
        let howl = filter_loop(noise(n, r), rate, &[(Band, f, 9.0)]);
        let up = Wander::new(turns, r);
        for i in 0..n {
            out[i] = (f64::from(out[i]) + f64::from(howl[i]) * g * (0.25 + 0.6 * up.at(i as f64 / n as f64)).max(0.0).powf(1.6)) as f32;
        }
    }
    mix(&mut out, &filter_loop(noise(n, r), rate, &[(Band, 2300.0, 0.5)]), 0.035);
    level(out, 0.12)
}

/// Thunder. Far off only the rolling is left. When it is `near` it starts with a crack that tears the air.
pub fn thunder(rate: f64, near: bool, take: u64) -> Vec<f32> {
    let r = &Random::new(1040 + take + if near { 80 } else { 0 });
    let mut out = silence(if near { 7.6 } else { 9.4 }, rate);
    let length = out.len() as f64 / rate;
    if near {
        // The nearest pieces of the channel are heard first, one on top of another.
        for n in 0..26 {
            let at = if n == 0 { 0.004 } else { 0.5 * r.next().powf(1.7) };
            let g = 1.6 * (-at / 0.2).exp() * r.between(0.4, 1.0);
            gust(&mut out, rate, r, at, r.ratio(500.0, 3400.0), 0.5, 0.001, r.between(0.008, 0.035), g);
            gust(&mut out, rate, r, at, r.ratio(110.0, 300.0), 0.7, 0.003, r.between(0.04, 0.1), g * 1.4);
        }
        gust(&mut out, rate, r, 0.01, 62.0, 0.8, 0.02, 0.5, 3.0);
    }
    // Then the rest of it arrives from further and further up, and from the hills around.
    let rolls = if near { 26 } else { 22 };
    for n in 0..rolls {
        let along = (f64::from(n) / f64::from(rolls)).powf(1.25);
        let at = if near { 0.15 } else { 0.0 } + (length - 3.0) * along * r.between(0.85, 1.15);
        let fade = if near { (-at / 2.3).exp() } else { (0.12 + at / 1.5).min(1.0) * (-(at - 1.5).max(0.0) / 2.7).exp() };
        let g = fade * (0.35 + r.next());
        gust(&mut out, rate, r, at, r.between(48.0, 92.0), 0.8, r.between(0.05, 0.22), r.between(0.2, 0.55), g * 2.6);
        gust(&mut out, rate, r, at, r.between(130.0, if near { 340.0 } else { 230.0 }), 0.7, r.between(0.03, 0.14), r.between(0.12, 0.34), g * if near { 1.05 } else { 0.55 });
    }
    // Miles of air let only the low notes through.
    if !near {
        out = filter_loop(out, rate, &[(Low, 260.0, 0.6)]);
    }
    for v in &mut out {
        *v = soften(f64::from(*v) * 0.5) as f32;
    }
    finish(out, 0.95, rate, 1.2)
}

// --- Water ---

/// A big river in a gorge: a steady roar with boulders under it, and hardly a single bubble to be made out.
pub fn big_river(rate: f64) -> Vec<f32> {
    let r = &Random::new(1080);
    let n = round(7.9 * rate) as usize;
    let mut out = vec![0.0f32; n];
    for (f, q, g, turns) in [(130.0, 0.6, 0.9, 6.0), (380.0, 0.45, 1.0, 7.0), (1100.0, 0.45, 0.75, 9.0), (3300.0, 0.4, 0.4, 11.0)] {
        let band = filter_loop(pink_loop(n, r), rate, &[(Band, f, q)]);
        let surge = Wander::new(turns, r);
        for i in 0..n {
            out[i] = (f64::from(out[i]) + f64::from(band[i]) * g * (1.0 + 0.16 * surge.at(i as f64 / n as f64))) as f32;
        }
    }
    for _ in 0..900 {
        let f = r.ratio(160.0, 1100.0);
        ring(&mut out, rate, r.next() * 7.9, f, 1.6 / f.powf(0.75), 0.2 * r.next().powi(3), Ring { bend: r.between(1.0, 6.0), attack: 0.002, ..RING });
    }
    level(out, 0.13)
}

/// A stone, or somebody's foot, going into water.
pub fn splash(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1090 + take);
    let mut out = silence(1.25, rate);
    gust(&mut out, rate, r, 0.0, 420.0, 0.6, 0.004, 0.045, 2.0);
    gust(&mut out, rate, r, 0.015, 2300.0, 0.4, 0.02, 0.12, 1.5);
    gust(&mut out, rate, r, 0.07, 4600.0, 0.45, 0.05, 0.2, 0.6);
    // The hollow behind it closes with a gulp, and drops rain down after.
    ring(&mut out, rate, 0.075, r.between(210.0, 300.0), 0.045, 0.9, Ring { bend: 7.0, attack: 0.008, ..ONCE });
    for _ in 0..130 {
        let at = 0.08 + 0.9 * r.next().powf(1.5);
        ring(&mut out, rate, at, r.ratio(700.0, 4200.0), r.between(0.002, 0.008), 0.3 * r.next().powi(2) * (1.1 - at), Ring { bend: r.between(3.0, 14.0), attack: 0.0008, ..ONCE });
    }
    finish(out, 0.7, rate, 0.12)
}

// --- Rock ---

/// A slope letting go: a rumble that is felt first, boulders knocking against each other, and gravel running on after them.
pub fn rockfall(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1100 + take);
    let mut out = silence(5.2, rate);
    let shape = |t: f64| (t / 0.7).min(1.0) * (-(t - 1.6).max(0.0) / 0.95).exp();
    let mut deep = Filter::new(Band, 68.0, 0.7, rate);
    let mut mid = Filter::new(Band, 240.0, 0.5, rate);
    let mut churn = 1.0;
    for (i, v) in out.iter_mut().enumerate() {
        if r.next() < 14.0 / rate {
            churn = 0.5 + r.next();
        }
        *v = ((deep.run(r.next() * 2.0 - 1.0) * 2.8 + mid.run(r.next() * 2.0 - 1.0) * 0.8 * churn) * shape(i as f64 / rate)) as f32;
    }
    for _ in 0..74 {
        let at = 0.25 + 3.6 * r.next().powf(1.25);
        rock(&mut out, rate, r, at, r.ratio(105.0, 900.0), 0.85 * shape(at) * (0.2 + r.next().powi(2)));
    }
    for _ in 0..700 {
        let at = 0.5 + 3.9 * r.next();
        let g = |r: &Random| 0.13 * r.next().powi(2) * (at / 1.5).min(1.0) * (-(at - 2.0).max(0.0) / 1.1).exp();
        ring(&mut out, rate, at, r.ratio(1200.0, 6200.0), 0.0012, g(r), Ring { phase: r.next() * 6.28, ..ONCE });
    }
    for v in &mut out {
        *v = soften(f64::from(*v) * 0.7) as f32;
    }
    finish(out, 0.95, rate, 0.4)
}

/// One rock hitting the road, bouncing a few times and breaking up.
pub fn rock_hit(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1120 + take);
    let mut out = silence(1.35, rate);
    ring(&mut out, rate, 0.0, r.between(58.0, 76.0), 0.05, 1.2, Ring { bend: -6.0, ..ONCE });
    let (mut at, mut gap, mut g) = (0.0, r.between(0.2, 0.3), 1.0);
    for n in 0..5 {
        rock(&mut out, rate, r, at, r.between(150.0, 250.0) * (1.0 + f64::from(n) * 0.2), g);
        for _ in 0..7 {
            rock(&mut out, rate, r, at + 0.004 + 0.07 * r.next(), r.ratio(700.0, 2600.0), g * 0.14 * r.next());
        }
        at += gap;
        gap *= r.between(0.55, 0.72);
        g *= 0.5;
    }
    finish(out, 0.9, rate, 0.12)
}

/// Hooves on tarmac. `take` 0 and 1 are one big animal walking, 2 and 3 a flock pattering by.
pub fn hooves(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1140 + take);
    let flock = take > 1;
    let mut out = silence(if flock { 1.5 } else { 1.35 }, rate);
    let mut step = |at: f64, g: f64, f: f64| {
        // The hollow of the hoof gives the clop, its hard rim the clip.
        ring(&mut out, rate, at, f, 0.0085, g, Ring { attack: 0.0004, ..ONCE });
        ring(&mut out, rate, at, f * 1.83, 0.005, g * 0.6, Ring { phase: 1.0, ..ONCE });
        ring(&mut out, rate, at + 0.0006, f * 3.4, 0.0022, g * 0.42, Ring { phase: 2.0, ..ONCE });
        ring(&mut out, rate, at, 120.0, 0.016, g * 0.4, Ring { attack: 0.001, ..ONCE });
        gust(&mut out, rate, r, at, 3100.0, 0.6, 0.0004, 0.003, g * 0.7);
    };
    if flock {
        for n in 0..34 {
            step(r.between(0.0, 1.32), r.between(0.15, 0.6) * ((PI * f64::from(n + 1)) / 36.0).sin().powf(0.4), r.ratio(1150.0, 2100.0));
        }
    } else {
        for (n, at) in [0.0, 0.29, 0.6, 0.88].into_iter().enumerate() {
            step(at + r.next() * 0.03, r.between(0.7, 1.0), if n % 2 == 1 { 760.0 } else { 640.0 } * r.between(0.95, 1.06));
        }
    }
    finish(out, 0.6, rate, 0.05)
}

// --- Bells, horns and cloth ---

/// Brass bells on the collar of a mule, shaken with every step.
pub fn mule_bell(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1160 + take);
    let mut out = silence(2.3, rate);
    let bells: [f64; 5] = std::array::from_fn(|_| r.ratio(1750.0, 3300.0));
    for stride in 0..4 {
        for f in bells {
            let at = f64::from(stride) * 0.47 + r.next() * 0.12;
            let g = r.between(0.2, 0.8);
            for (k, d, a) in [(1.0, 0.13, 1.0), (2.63, 0.05, 0.5), (1.004, 0.12, 0.5), (4.9, 0.02, 0.25)] {
                ring(&mut out, rate, at, f * k, d, g * a, Ring { phase: r.next(), ..ONCE });
            }
        }
    }
    finish(out, 0.45, rate, 0.2)
}

/// Bells of a whole flock, all over the hillside, as a loop.
pub fn flock_bells(rate: f64) -> Vec<f32> {
    let r = &Random::new(1170);
    let mut out = silence(7.1, rate);
    for _ in 0..9 {
        let f = r.ratio(620.0, 2300.0);
        let loud = 0.15 + 0.85 * r.next().powi(2);
        let mut at = r.next() * 1.6;
        while at < 7.1 {
            let g = loud * r.between(0.3, 1.0);
            for (k, d, a) in [(1.0, 0.085, 1.0), (1.52, 0.07, 0.6), (2.47, 0.04, 0.45), (3.7, 0.02, 0.25)] {
                ring(&mut out, rate, at, f * k, d, g * a, Ring { phase: r.next(), ..RING });
            }
            at += if r.next() < 0.35 { r.between(0.7, 1.8) } else { r.between(0.13, 0.42) };
        }
    }
    level(out, 0.05)
}

/// The long horns of a monastery: two of them, so low that they are felt, breathing in turns so that the note never quite stops.
pub fn long_horns(rate: f64) -> Vec<f32> {
    let r = &Random::new(1180);
    let mut out = silence(10.2, rate);
    let bore: [Formant; 5] = [(118.0, 2.2, 1.0), (240.0, 3.0, 0.95), (470.0, 3.0, 0.6), (900.0, 3.0, 0.26), (1700.0, 3.0, 0.08)];
    for (at, f, span, g) in [(0.0, 58.3, 5.6, 1.0), (1.2, 59.1, 5.2, 0.85), (4.9, 58.4, 5.2, 0.9)] {
        let line = [
            (0.0, f * 0.9, 0.0, 1.0), (0.5, f * 0.985, 0.55, 1.0), (1.1, f, 0.85, 1.0), (span * 0.65, f * 1.004, 1.0, 1.0), (span * 0.88, f * 0.995, 0.65, 1.0), (span, f * 0.93, 0.0, 1.0),
        ];
        speak(&mut out, rate, r, at, &line, g, Throat { open: &bore, tremble: Some((4.6, 0.1, 0.004)), grit: 0.05, breath: 0.12, ..Throat::default() }, false);
    }
    finish(out, 0.75, rate, 0.4)
}

/// Prayers in a monastery: a big drum, a hand bell shaken over it, and cymbals.
pub fn puja(rate: f64) -> Vec<f32> {
    let r = &Random::new(1190);
    let mut out = silence(7.4, rate);
    for n in 0..5 {
        let at = f64::from(n) * 1.16;
        ring(&mut out, rate, at, 74.0, 0.21, 1.0, Ring { bend: -1.4, attack: 0.003, ..ONCE });
        ring(&mut out, rate, at, 131.0, 0.09, 0.5, Ring { attack: 0.002, ..ONCE });
        gust(&mut out, rate, r, at, 700.0, 0.7, 0.001, 0.012, 0.7);
    }
    let (mut n, mut at) = (0.0f64, 0.3);
    while at < 5.4 {
        let g = 0.17 * (0.5 + 0.5 * (n * 0.33).sin().powi(2));
        for (k, d, a) in [(1.0, 0.24, 1.0), (1.006, 0.22, 0.7), (2.71, 0.1, 0.5), (5.1, 0.04, 0.3)] {
            ring(&mut out, rate, at, 1710.0 * k, d, g * a, Ring { phase: r.next(), ..ONCE });
        }
        n += 1.0;
        at += r.between(0.1, 0.17);
    }
    for at in [1.16, 3.48, 4.64] {
        for f in [2900.0, 4300.0, 6100.0, 8000.0] {
            gust(&mut out, rate, r, at, f, 5.0, 0.004, r.between(0.28, 0.5), 0.75);
        }
    }
    finish(out, 0.6, rate, 0.4)
}

/// The small bell that people ring as they enter a temple by the road.
pub fn shrine_bell(rate: f64) -> Vec<f32> {
    let r = &Random::new(1200);
    let mut out = silence(3.6, rate);
    for (at, g) in [(0.0, 1.0), (0.43, 0.75), (0.95, 0.55)] {
        for (k, d, a) in [(0.5, 0.6, 0.35), (1.0, 0.62, 1.0), (1.005, 0.58, 0.7), (1.2, 0.34, 0.6), (1.52, 0.24, 0.3), (2.03, 0.26, 0.6), (2.74, 0.15, 0.4), (4.1, 0.08, 0.3), (5.6, 0.045, 0.2)] {
            ring(&mut out, rate, at, 887.0 * k, d, g * a * r.between(0.85, 1.1), Ring { phase: r.next(), ..ONCE });
        }
    }
    finish(out, 0.6, rate, 0.4)
}

/// Strings of thin prayer flags. Each beats at a pace of its own, faster in the gusts.
pub fn prayer_flags(rate: f64) -> Vec<f32> {
    let r = &Random::new(1210);
    let n = round(5.3 * rate) as usize;
    let mut out = vec![0.0f32; n];
    for _ in 0..5 {
        let cloth = noise(n, r);
        let cloth = filter_loop(cloth, rate, &[(Band, r.ratio(1100.0, 3000.0), 0.7)]);
        let beats = round(r.between(7.0, 15.0) * 5.3);
        let gusts = Wander::new(6.0, r);
        let slip = Wander::new(11.0, r);
        let loud = r.between(0.4, 1.0);
        for i in 0..n {
            let t = i as f64 / n as f64;
            let turn = beats * t + slip.at(t) * 1.4;
            let turn = turn - turn.floor();
            let snap = (-7.0 * turn).exp() * (1.0 - (-90.0 * turn).exp());
            out[i] = (f64::from(out[i]) + f64::from(cloth[i]) * loud * (0.05 + snap * (0.6 + 0.55 * gusts.at(t)).max(0.0))) as f32;
        }
    }
    level(out, 0.08)
}

// --- People ---

/// The mouth at a, o, e, i and u.
pub(super) const VOWELS: [[Formant; 3]; 5] = [
    [(720.0, 7.0, 1.0), (1180.0, 8.0, 0.75), (2550.0, 9.0, 0.35)], [(510.0, 7.0, 1.0), (880.0, 8.0, 0.7), (2450.0, 9.0, 0.22)], [(480.0, 7.0, 1.0), (1850.0, 9.0, 0.5), (2600.0, 9.0, 0.35)],
    [(310.0, 6.0, 1.0), (2250.0, 10.0, 0.32), (3000.0, 10.0, 0.25)], [(330.0, 6.0, 1.0), (800.0, 8.0, 0.4), (2300.0, 9.0, 0.12)],
];

/// One person talking: syllables that run together, then a pause for breath. It goes round the end of the loop.
pub(super) fn chatter(out: &mut [f32], rate: f64, r: &Random, pitch: f64, gain: f64) {
    let seconds = out.len() as f64 / rate;
    let mut at = r.next() * 1.5;
    let mut left = 4;
    while at < seconds - 0.3 {
        let span = r.between(0.11, 0.24);
        let f = pitch * r.between(0.86, 1.2);
        let line = [(0.0, f * 0.96, 0.0, 1.0), (span * 0.25, f, 1.0, 1.0), (span * 0.7, f * r.between(0.9, 1.08), 0.8, 1.0), (span, f * 0.92, 0.0, 1.0)];
        speak(out, rate, r, at, &line, gain * r.between(0.5, 1.0), Throat { open: &VOWELS[r.below(VOWELS.len())], grit: 0.08, breath: 0.12, ..Throat::default() }, true);
        at += span * r.between(0.9, 1.15);
        left -= 1;
        if left > 0 {
            continue;
        }
        left = 3 + (r.next() * 9.0) as i32;
        at += r.between(0.25, 1.3);
    }
}

/// A town from inside it, a street or two away: voices without words, and work going on.
pub fn town_murmur(rate: f64) -> Vec<f32> {
    let r = &Random::new(1230);
    let mut out = silence(9.1, rate);
    let n = out.len();
    for who in 0..7 {
        let pitch = if who % 3 == 0 { r.between(190.0, 250.0) } else { r.between(105.0, 155.0) };
        chatter(&mut out, rate, r, pitch, 0.25 + 0.75 * r.next());
    }
    // Walls and distance take the edge off.
    let mut out = level(filter_loop(out, rate, &[(Low, 1500.0, 0.6)]), 0.05);
    let hum = filter_loop(pink_loop(n, r), rate, &[(Band, 170.0, 0.45)]);
    let swell = Wander::new(4.0, r);
    for i in 0..n {
        out[i] = (f64::from(out[i]) + f64::from(hum[i]) * 0.2 * (1.0 + 0.3 * swell.at(i as f64 / n as f64))) as f32;
    }
    for start in [1.7, 6.2] {
        for n in 0..6 {
            for (k, d, a) in [(1.0, 0.03, 1.0), (2.3, 0.02, 0.6), (4.1, 0.01, 0.3)] {
                ring(&mut out, rate, start + f64::from(n) * 0.34 + r.next() * 0.03, 640.0 * k, d, 0.05 * a, RING);
            }
        }
    }
    level(out, 0.08)
}

/// A bazaar from close by: more people, somebody calling out what he sells, steel pots and scooter bells.
pub fn bazaar(rate: f64) -> Vec<f32> {
    let r = &Random::new(1250);
    let mut out = silence(8.3, rate);
    for who in 0..8 {
        let pitch = if who % 3 == 0 { r.between(200.0, 265.0) } else { r.between(110.0, 165.0) };
        chatter(&mut out, rate, r, pitch, 0.25 + 0.75 * r.next().powi(2));
    }
    for (at, f) in [(1.1, 215.0), (2.4, 228.0), (5.6, 210.0)] {
        let line = [(0.0, f * 0.9, 0.0, 1.0), (0.06, f * 1.1, 1.0, 1.0), (0.35, f * 1.25, 1.0, 1.0), (0.7, f, 0.8, 1.0), (0.95, f * 0.8, 0.0, 1.0)];
        speak(&mut out, rate, r, at, &line, 1.7, Throat { open: &VOWELS[0], shut: Some(&VOWELS[1]), tremble: Some((5.5, 0.12, 0.012)), grit: 0.12, breath: 0.1 }, false);
    }
    let mut out = level(out, 0.06);
    for _ in 0..26 {
        let (at, f, g) = (r.next() * 8.3, r.ratio(1150.0, 3400.0), 0.13 * r.next().powi(2));
        for (k, d, a) in [(1.0, 0.06, 1.0), (2.71, 0.04, 0.6), (5.1, 0.02, 0.3)] {
            ring(&mut out, rate, at, f * k, d, g * a, Ring { phase: r.next(), ..RING });
        }
    }
    level(out, 0.085)
}

/// Somebody driving animals along: short, hard cries from the chest.
pub fn shout(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1270 + take);
    let mut out = silence(1.5, rate);
    let f = [176.0, 205.0, 158.0][take as usize % 3];
    let mut cry = |at: f64, line: &[Say], open: &[Formant], shut: &[Formant], g: f64| {
        gust(&mut out, rate, r, (at - 0.03).max(0.0), 1500.0, 0.6, 0.02, 0.018, 0.16 * g);
        let line: Vec<Say> = line.iter().map(|&(t, k, a, m)| (t, k * f, a, m)).collect();
        speak(&mut out, rate, r, at, &line, g, Throat { open, shut: Some(shut), grit: 0.16, breath: 0.16, ..Throat::default() }, false);
    };
    let [a, o, e, i, u] = &VOWELS;
    match take % 3 {
        0 => {
            cry(0.0, &[(0.0, 0.9, 0.0, 0.0), (0.04, 1.2, 1.0, 0.3), (0.2, 1.3, 1.0, 1.0), (0.3, 1.0, 0.0, 1.0)], a, o, 1.0);
            cry(0.42, &[(0.0, 1.0, 0.0, 0.0), (0.04, 1.35, 1.0, 0.0), (0.42, 1.42, 1.0, 0.2), (0.66, 1.0, 0.0, 0.0)], a, o, 1.0);
        }
        1 => {
            for n in [0.0, 1.0, 2.0] {
                cry(n * 0.33, &[(0.0, 1.0, 0.0, 1.0), (0.03, 1.3, 1.0, 1.0), (0.13, 1.2, 0.8, 0.0), (0.2, 0.95, 0.0, 0.0)], e, u, 1.0 - n * 0.12);
            }
        }
        _ => cry(0.0, &[(0.0, 1.0, 0.0, 0.0), (0.08, 1.25, 1.0, 0.0), (0.45, 1.5, 1.0, 0.6), (0.85, 1.55, 0.9, 1.0), (1.2, 1.1, 0.0, 1.0)], i, o, 1.0),
    }
    finish(out, 0.65, rate, 0.06)
}

/// A shepherd whistling through his fingers to his dog.
pub fn whistle(rate: f64, take: u64) -> Vec<f32> {
    let r = &Random::new(1290 + take);
    let mut out = silence(1.9, rate);
    let voice = Voice { harmonics: &[1.0, 0.07, 0.02], shake: Some((7.0, 0.004)), breath: 0.16, ..Voice::default() };
    if take == 0 {
        sing(&mut out, rate, r, 0.0, &[(0.0, 1500.0, 0.0), (0.03, 1750.0, 1.0), (0.24, 2900.0, 1.0), (0.3, 2850.0, 0.0)], 1.0, voice);
        sing(&mut out, rate, r, 0.38, &[(0.0, 2900.0, 0.0), (0.03, 3000.0, 1.0), (0.5, 2050.0, 0.95), (0.85, 1700.0, 0.6), (1.0, 1600.0, 0.0)], 1.0, voice);
    } else {
        for at in [0.0, 0.32, 0.64] {
            sing(&mut out, rate, r, at, &[(0.0, 1900.0, 0.0), (0.02, 2050.0, 1.0), (0.12, 2700.0, 1.0), (0.22, 2350.0, 0.8), (0.27, 2200.0, 0.0)], 1.0, voice);
        }
    }
    finish(out, 0.5, rate, 0.05)
}

// --- Machines and fire ---

/// A metro train on its viaduct: steel on steel, motors singing, and two axles at a time over every joint.
pub fn metro(rate: f64) -> Vec<f32> {
    let r = &Random::new(1310);
    let n = round(4.2 * rate) as usize;
    let mut out = filter_loop(pink_loop(n, r), rate, &[(Band, 620.0, 0.4)]);
    let roll = filter_loop(noise(n, r), rate, &[(Band, 2300.0, 0.5)]);
    let deck = filter_loop(pink_loop(n, r), rate, &[(Band, 85.0, 0.7)]);
    let swell = Wander::new(9.0, r);
    for i in 0..n {
        out[i] = ((f64::from(out[i]) + f64::from(roll[i]) * 0.12 + f64::from(deck[i]) * 0.9) * (1.0 + 0.12 * swell.at(i as f64 / n as f64))) as f32;
    }
    for (f, g) in [(327.0, 0.1), (654.0, 0.075), (981.0, 0.05), (1308.0, 0.022), (1175.0, 0.03)] {
        let cycles = round((f * n as f64) / rate);
        let sway = Wander::new(5.0, r);
        for (i, v) in out.iter_mut().enumerate() {
            *v = (f64::from(*v) + g * ((TAU * cycles * i as f64) / n as f64 + sway.at(i as f64 / n as f64) * 1.6).sin()) as f32;
        }
    }
    for joint in 0..6 {
        for (d, g) in [(0.0, 1.0), (0.115, 0.85)] {
            let at = f64::from(joint) * 0.7 + d;
            ring(&mut out, rate, at, 96.0, 0.03, 0.85 * g, Ring { attack: 0.002, ..RING });
            for f in [410.0, 830.0, 1720.0] {
                ring(&mut out, rate, at, f * r.between(0.97, 1.03), 0.012, 0.34 * g, Ring { phase: r.next() * 6.28, attack: 0.0006, ..RING });
            }
        }
    }
    level(out, 0.13)
}

/// Wood burning: a low flutter, and sap that spits and cracks in runs.
pub fn fire(rate: f64) -> Vec<f32> {
    let r = &Random::new(1330);
    let n = round(5.9 * rate) as usize;
    let mut out = filter_loop(pink_loop(n, r), rate, &[(Band, 150.0, 0.6)]);
    let hiss = filter_loop(noise(n, r), rate, &[(Band, 3400.0, 0.4)]);
    let lick = Wander::new(38.0, r);
    let heat = Wander::new(5.0, r);
    for i in 0..n {
        let t = i as f64 / n as f64;
        out[i] = (f64::from(out[i]) * 0.55 * (1.0 + 0.45 * lick.at(t)) + f64::from(hiss[i]) * 0.03 * (1.0 + 0.4 * heat.at(t))) as f32;
    }
    for _ in 0..34 {
        let mut at = r.next() * 5.9;
        let mut k = 0.0;
        while k < 1.0 + r.next() * 9.0 {
            let g = 0.1 + 0.9 * r.next().powi(4);
            ring(&mut out, rate, at, r.ratio(1100.0, 6400.0), r.ratio(0.0004, 0.0016), g, Ring { phase: r.next() * 6.28, ..RING });
            if g > 0.4 {
                ring(&mut out, rate, at, r.ratio(320.0, 800.0), 0.004, g * 0.6, Ring { phase: r.next() * 6.28, ..RING });
            }
            k += 1.0;
            at += r.next().powi(2) * 0.09;
        }
    }
    level(out, 0.08)
}
