//! Small tools for making sounds from nothing. Everything here is plain arithmetic on slices.
//! Loops are made on a circle: grains wrap round the end, and filters run through once unheard so that they start where
//! they finish.
//!
//! The sums are done in the same order as in the original, so a sound comes out the same to within rounding. Ringing tones
//! are the exception: they turn a pointer instead of asking for a sine at every sample, which gives the same numbers sooner.

use std::cell::Cell;
use std::f64::consts::PI;

pub const TAU: f64 = 2.0 * PI;

/// `Math.round`: halves go up, also below zero.
pub fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// A silent stretch of so many seconds.
pub fn silence(seconds: f64, rate: f64) -> Vec<f32> {
    vec![0.0; round(seconds * rate) as usize]
}

/// Repeatable random numbers from 0 to 1. The state sits in a cell so that several may be drawn within one call, in the
/// order in which they are written.
pub struct Random(Cell<u32>);

impl Random {
    pub fn new(seed: u64) -> Self {
        let s = seed.wrapping_mul(2_654_435_761) as u32;
        Self(Cell::new(if s == 0 { 1 } else { s }))
    }

    pub fn next(&self) -> f64 {
        let mut s = self.0.get();
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0.set(s);
        f64::from(s) / 4_294_967_296.0
    }

    /// A number spread around zero in the usual bell shape, with a deviation of one.
    pub fn normal(&self) -> f64 {
        let far = (-2.0 * (1.0 - self.next() * 0.999999).ln()).sqrt();
        far * (TAU * self.next()).cos()
    }

    pub fn between(&self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }

    /// Spread evenly by ratio rather than by difference, which is how pitch is heard.
    pub fn ratio(&self, a: f64, b: f64) -> f64 {
        a * (b / a).powf(self.next())
    }

    /// A whole number below `count`.
    pub fn below(&self, count: usize) -> usize {
        ((self.next() * count as f64) as usize).min(count - 1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FilterKind {
    Low,
    High,
    Band,
}

/// Two-pole filter. `Band` passes its centre at full strength.
#[derive(Clone)]
pub struct Filter {
    c: [f64; 5],
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Filter {
    pub fn new(kind: FilterKind, frequency: f64, q: f64, rate: f64) -> Self {
        let w = (TAU * frequency.min(rate * 0.48)) / rate;
        let cos = w.cos();
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let [b0, b1, b2] = match kind {
            FilterKind::Low => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            FilterKind::High => [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            FilterKind::Band => [alpha, 0.0, -alpha],
        };
        Self { c: [b0 / a0, b1 / a0, b2 / a0, (-2.0 * cos) / a0, (1.0 - alpha) / a0], x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }

    #[inline]
    pub fn run(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.c;
        let y = b0 * x + b1 * self.x1 + b2 * self.x2 - a1 * self.y1 - a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Filters a loop in place. The unheard first round leaves every filter in the state that the loop ends in.
pub fn filter_loop(mut samples: Vec<f32>, rate: f64, stages: &[(FilterKind, f64, f64)]) -> Vec<f32> {
    for &(kind, frequency, q) in stages {
        let mut filter = Filter::new(kind, frequency, q, rate);
        for &v in &samples[samples.len().saturating_sub(rate as usize)..] {
            filter.run(f64::from(v));
        }
        for v in &mut samples {
            *v = filter.run(f64::from(*v)) as f32;
        }
    }
    samples
}

pub fn noise(length: usize, r: &Random) -> Vec<f32> {
    (0..length).map(|_| (r.next() * 2.0 - 1.0) as f32).collect()
}

/// Noise that loses three decibels an octave, as most natural noise roughly does. It joins up end to end.
pub fn pink_loop(length: usize, r: &Random) -> Vec<f32> {
    let white = noise(length, r);
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    let mut step = |w: f32| {
        let w = f64::from(w);
        a = 0.99765 * a + w * 0.099046;
        b = 0.963 * b + w * 0.2965164;
        c = 0.57 * c + w * 1.0526913;
        ((a + b + c + w * 0.1848) * 0.2) as f32
    };
    for &w in &white[length - length.min(48000)..] {
        step(w);
    }
    white.iter().map(|&w| step(w)).collect()
}

/// Slow wandering between about -1 and 1 that joins up end to end.
pub struct Wander {
    /// Whole turns in the loop, where it starts, and how much it counts.
    parts: [(f64, f64, f64); 5],
    total: f64,
}

impl Wander {
    /// `turns` is how many swings fit in the loop.
    pub fn new(turns: f64, r: &Random) -> Self {
        let parts = std::array::from_fn(|i| {
            let i = i as f64;
            (round(turns * (0.35 + i * 0.33)).max(1.0), r.next() * PI * 2.0, 1.0 / (1.0 + i * 0.35))
        });
        let total = parts.iter().map(|p: &(f64, f64, f64)| p.2 * p.2).sum::<f64>().sqrt();
        Self { parts, total }
    }

    pub fn at(&self, t: f64) -> f64 {
        self.parts.iter().map(|&(n, phase, a)| a * (TAU * n * t + phase).sin()).sum::<f64>() / self.total
    }

    /// The same for `length` even steps round the loop, one after another, which needs hardly any sines.
    pub fn steps(&self, length: usize) -> impl Iterator<Item = f64> {
        let total = self.total;
        let mut turning = self.parts.map(|(n, phase, a)| (Pointer::new(phase, a), Pointer::new(TAU * n / length as f64, 1.0)));
        (0..length).map(move |_| {
            let mut sum = 0.0;
            for (now, step) in &mut turning {
                sum += now.sin;
                *now = now.times(*step);
            }
            sum / total
        })
    }
}

/// A turning pointer, whose height is a sine.
#[derive(Clone, Copy)]
struct Pointer {
    cos: f64,
    sin: f64,
}

impl Pointer {
    fn new(angle: f64, length: f64) -> Self {
        Self { cos: angle.cos() * length, sin: angle.sin() * length }
    }

    #[inline]
    fn times(self, by: Self) -> Self {
        Self { cos: self.cos * by.cos - self.sin * by.sin, sin: self.cos * by.sin + self.sin * by.cos }
    }
}

/// How a tone rings: where in its swing it starts, how its pitch bends a second, and the seconds that it takes to rise.
#[derive(Clone, Copy)]
pub struct Ring {
    pub phase: f64,
    pub bend: f64,
    pub attack: f64,
    /// Whether it goes round the end of a loop. Otherwise it stops there.
    pub wrap: bool,
}

pub const RING: Ring = Ring { phase: 0.0, bend: 0.0, attack: 0.0, wrap: true };
/// For sounds that are played once.
pub const ONCE: Ring = Ring { wrap: false, ..RING };

/// Adds a ringing tone that dies away.
#[allow(clippy::too_many_arguments)]
pub fn ring(out: &mut [f32], rate: f64, at: f64, frequency: f64, decay: f64, gain: f64, how: Ring) {
    let Ring { phase, bend, attack, wrap } = how;
    let mut left = (decay * 7.0 * rate).ceil().min(out.len() as f64) as usize;
    let start = (at * rate).floor();
    if left == 0 || (start >= out.len() as f64 && !wrap) {
        return;
    }
    let fall = (-1.0 / (decay * rate)).exp();
    let rise = (attack * rate).max(1.0);
    let mut step = (TAU * frequency) / rate;
    let change = (bend / rate).exp();
    let mut now = Pointer::new(phase, gain);
    let mut turn = Pointer::new(step, fall);

    let mut i = 0usize;
    // What would come before the first sample goes unheard, though it still counts.
    while start + (i as f64) < 0.0 && left > 0 {
        now = now.times(turn);
        turn = turn.times(slight(step * (change - 1.0)));
        step *= change;
        i += 1;
        left -= 1;
    }
    let mut k = start.max(0.0) as usize % out.len();
    while left > 0 {
        let run = left.min(out.len() - k);
        let place = &mut out[k..k + run];
        let mut done = 0;
        while done < run && (i as f64) < rise {
            place[done] = (f64::from(place[done]) + now.sin * (i as f64 / rise)) as f32;
            now = now.times(turn);
            if bend != 0.0 {
                turn = turn.times(slight(step * (change - 1.0)));
                step *= change;
            }
            i += 1;
            done += 1;
        }
        let place = &mut place[done..];
        if bend == 0.0 {
            now = steady(place, now, turn);
        } else {
            for v in place.iter_mut() {
                *v = (f64::from(*v) + now.sin) as f32;
                now = now.times(turn);
                turn = turn.times(slight(step * (change - 1.0)));
                step *= change;
            }
        }
        i += place.len();
        left -= run;
        if !wrap {
            return;
        }
        k = 0;
    }
}

/// A turn by so little that its sine need not be looked up.
#[inline]
fn slight(d: f64) -> Pointer {
    Pointer { cos: 1.0 - d * d / 2.0, sin: d - d * d * d / 6.0 }
}

/// Four pointers a sample apart, each turning four samples at a time, so that the processor can work on all of them at once.
fn steady(out: &mut [f32], from: Pointer, turn: Pointer) -> Pointer {
    let second = from.times(turn);
    let third = second.times(turn);
    let two = turn.times(turn);
    let four = two.times(two);
    let mut cos = [from.cos, second.cos, third.cos, third.times(turn).cos];
    let mut sin = [from.sin, second.sin, third.sin, third.times(turn).sin];
    let mut chunks = out.chunks_exact_mut(4);
    for part in &mut chunks {
        for n in 0..4 {
            part[n] = (f64::from(part[n]) + sin[n]) as f32;
            let c = cos[n] * four.cos - sin[n] * four.sin;
            sin[n] = cos[n] * four.sin + sin[n] * four.cos;
            cos[n] = c;
        }
    }
    let mut now = Pointer { cos: cos[0], sin: sin[0] };
    for v in chunks.into_remainder() {
        *v = (f64::from(*v) + now.sin) as f32;
        now = now.times(turn);
    }
    now
}

pub fn rms(a: &[f32]) -> f64 {
    (a.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / a.len().max(1) as f64).sqrt()
}

pub fn peak(a: &[f32]) -> f64 {
    f64::from(a.iter().fold(0.0f32, |most, v| most.max(v.abs())))
}

/// Removes any constant offset, then sets the average level. Rare peaks are rounded off rather than cut.
pub fn level(mut a: Vec<f32>, target: f64) -> Vec<f32> {
    let mean = a.iter().map(|&v| f64::from(v)).sum::<f64>() / a.len().max(1) as f64;
    for v in &mut a {
        *v = (f64::from(*v) - mean) as f32;
    }
    let k = target / rms(&a).max(1e-9);
    for v in &mut a {
        *v = soften(f64::from(*v) * k) as f32;
    }
    a
}

/// Sets the highest peak of a one-off sound, and fades its last few milliseconds.
pub fn finish(mut a: Vec<f32>, top: f64, rate: f64, fade: f64) -> Vec<f32> {
    let k = top / peak(&a).max(1e-9);
    let length = a.len();
    let tail = round(fade * rate).min(length as f64);
    for (i, v) in a.iter_mut().enumerate() {
        *v = (f64::from(*v) * (k * ((length - 1 - i) as f64 / tail).min(1.0))) as f32;
    }
    a
}

/// The fade that suits most one-off sounds.
pub const FADE: f64 = 0.012;

/// Leaves quiet samples alone and never lets a loud one pass 1.
pub fn soften(v: f64) -> f64 {
    let m = v.abs();
    if m < 0.6 { v } else { v.signum() * (0.6 + 0.4 * ((m - 0.6) / 0.4).tanh()) }
}

pub fn mix(out: &mut [f32], other: &[f32], gain: f64) {
    for (v, &o) in out.iter_mut().zip(other) {
        *v = (f64::from(*v) + f64::from(o) * gain) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plain way of ringing, straight from the original.
    fn slow(out: &mut [f32], rate: f64, at: f64, frequency: f64, decay: f64, gain: f64, how: Ring) {
        let length = (out.len()).min((decay * 7.0 * rate).ceil() as usize);
        let start = (at * rate).floor() as usize;
        let fall = (-1.0 / (decay * rate)).exp();
        let rise = (how.attack * rate).max(1.0);
        let (mut level, mut angle, mut step) = (gain, how.phase, TAU * frequency / rate);
        let change = (how.bend / rate).exp();
        for i in 0..length {
            let mut k = start + i;
            if k >= out.len() {
                if !how.wrap {
                    return;
                }
                k %= out.len();
            }
            out[k] = (f64::from(out[k]) + angle.sin() * level * if (i as f64) < rise { i as f64 / rise } else { 1.0 }) as f32;
            level *= fall;
            angle += step;
            step *= change;
        }
    }

    #[test]
    fn a_turning_pointer_rings_like_a_sine() {
        for (n, how) in [RING, ONCE, Ring { phase: 1.3, attack: 0.002, ..RING }, Ring { bend: 26.0, attack: 0.0008, ..RING }, Ring { bend: -14.0, ..ONCE }].into_iter().enumerate() {
            let (mut quick, mut plain) = (vec![0.0f32; 9001], vec![0.0f32; 9001]);
            for (at, f, decay) in [(0.0, 440.0, 0.03), (0.4, 5200.0, 0.006), (0.36, 90.0, 0.02), (0.7, 700.0, 0.004)] {
                ring(&mut quick, 22050.0, at, f, decay, 0.8, how);
                slow(&mut plain, 22050.0, at, f, decay, 0.8, how);
            }
            for (i, (a, b)) in quick.iter().zip(&plain).enumerate() {
                assert!((a - b).abs() < 2e-6, "case {n}, sample {i}: {a} and {b}");
            }
        }
    }

    #[test]
    fn wandering_in_steps_is_the_same_as_asking() {
        let wander = Wander::new(9.0, &Random::new(3));
        for (i, v) in wander.steps(40_000).enumerate() {
            assert!((v - wander.at(i as f64 / 40_000.0)).abs() < 1e-9);
        }
    }
}
