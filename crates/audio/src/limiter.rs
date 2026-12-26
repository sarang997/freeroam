//! Keeps a crash from clipping. It follows the compressor that browsers have, so that the game is as loud as the original.

use std::f32::consts::FRAC_PI_2;

use super::param::{Block, QUANTUM};

const THRESHOLD: f32 = -9.0;
const KNEE: f32 = 9.0;
const RATIO: f32 = 9.0;
const ATTACK: f32 = 0.003;
const RELEASE: f32 = 0.16;
/// Seconds that it looks ahead.
const AHEAD: f32 = 0.006;
/// Frames between two decisions about where the gain is heading.
const STEP: usize = 32;
const LINE: usize = 2048;
/// Entries in the table of how much each level is turned down, and the level at its end.
const ENTRIES: usize = 1024;
const TOP: f32 = 8.0;

fn decibels(v: f32) -> f32 {
    20.0 * v.log10()
}

fn linear(db: f32) -> f32 {
    10f32.powf(0.05 * db)
}

/// What comes out for what goes in: the same up to the threshold, then a bend, then a ninth of the rise.
struct Curve {
    from: f32,
    k: f32,
    /// Where the bend ends, in decibels in and out.
    bent: f32,
    bent_out: f32,
}

impl Curve {
    fn new() -> Self {
        let mut it = Self { from: linear(THRESHOLD), k: 5.0, bent: THRESHOLD + KNEE, bent_out: 0.0 };
        // The bend has to end as steep as the line that follows.
        let x = linear(it.bent);
        let (mut least, mut most) = (0.1f32, 10000.0f32);
        for _ in 0..15 {
            let slope = (decibels(it.knee(x * 1.001)) - decibels(it.knee(x))) / (decibels(x * 1.001) - decibels(x));
            if slope < 1.0 / RATIO { most = it.k } else { least = it.k }
            it.k = (least * most).sqrt();
        }
        it.bent_out = decibels(it.knee(x));
        it
    }

    fn knee(&self, x: f32) -> f32 {
        if x < self.from { x } else { self.from + (1.0 - (-self.k * (x - self.from)).exp()) / self.k }
    }

    fn at(&self, x: f32) -> f32 {
        if decibels(x) < self.bent { self.knee(x) } else { linear(self.bent_out + (decibels(x) - self.bent) / RATIO) }
    }
}

pub struct Limiter {
    /// Share that is left of each level, and how fast that may recover.
    table: Box<[(f32, f32)]>,
    makeup: f32,
    /// How many frames the release takes, as a curve through the depth of the reduction.
    release: [f32; 5],
    attack: f32,
    line: [Box<[f32]>; 2],
    at: usize,
    ahead: usize,
    /// Level that the ear has made up its mind about, and the gain on its way there.
    average: f32,
    gain: f32,
    deepest: Option<f32>,
}

impl Limiter {
    pub fn new(rate: f32) -> Self {
        let curve = Curve::new();
        let recover = 0.0025 * rate;
        let table = (0..=ENTRIES)
            .map(|i| {
                let x = i as f32 * TOP / ENTRIES as f32;
                let left = if x <= 0.0001 { 1.0 } else { (curve.at(x) / x).min(1.0) };
                (left, linear((-decibels(left)).max(2.0) / recover) - 1.0)
            })
            .collect();
        let frames = rate * RELEASE;
        let [a, b, c, d] = [0.09, 0.16, 0.42, 0.98].map(|zone| zone * frames);
        Self {
            table,
            makeup: (1.0 / curve.at(1.0)).powf(0.6),
            release: [
                a,
                -1.578_832 * a + 2.330_583_8 * b - 0.914_119_4 * c + 0.162_367_75 * d,
                0.533_414_3 * a - 1.272_736_8 * b + 0.925_885_6 * c - 0.186_563_1 * d,
                0.087_834_63 * a - 0.169_416_3 * b + 0.085_880_58 * c - 0.004_298_914 * d,
                -0.042_416_885 * a + 0.111_569_38 * b - 0.097_646_765 * c + 0.028_494_263 * d,
            ],
            attack: ATTACK * rate,
            line: [0, 1].map(|_| vec![0.0; LINE].into()),
            at: 0,
            ahead: ((AHEAD * rate) as usize).min(LINE - 1),
            average: 0.0,
            gain: 1.0,
            deepest: None,
        }
    }

    /// How much it turns quiet sounds up.
    #[cfg(test)]
    pub fn makeup(&self) -> f32 {
        self.makeup
    }

    /// Share of a level that it lets through, and how fast it recovers from there.
    #[inline]
    fn hear(&self, level: f32) -> (f32, f32) {
        let at = (level * (ENTRIES as f32 / TOP)).min(ENTRIES as f32 - 0.001);
        let k = at as usize;
        let (a, b) = (self.table[k], self.table[k + 1]);
        let u = at - k as f32;
        (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u)
    }

    pub fn run(&mut self, [left, right]: &mut [Block; 2]) {
        for from in (0..QUANTUM).step_by(STEP) {
            // The gain is bent by a sine at the end, so its goal is bent the other way.
            let goal = self.average.asin() / FRAC_PI_2;
            let depth = decibels(self.gain / goal.max(1e-6));
            let pace = if goal > self.gain {
                self.deepest = None;
                // The deeper it is, the faster it lets go.
                let x = 0.25 * (depth.clamp(-12.0, 0.0) + 12.0);
                let [a, b, c, d, e] = self.release;
                linear(5.0 / (a + x * (b + x * (c + x * (d + x * e)))))
            } else {
                let deepest = self.deepest.map_or(depth, |was| was.max(depth));
                self.deepest = Some(deepest);
                1.0 - (0.25 / deepest.max(0.5)).powf(1.0 / self.attack)
            };
            for i in from..from + STEP {
                let level = left[i].abs().max(right[i].abs());
                let (wanted, recover) = self.hear(level);
                self.average = if wanted > self.average { (self.average + (wanted - self.average) * recover).min(1.0) } else { wanted };
                self.gain = if pace < 1.0 { self.gain + (goal - self.gain) * pace } else { (self.gain * pace).min(1.0) };
                let gain = self.makeup * quarter_sine(self.gain);
                let old = (self.at + LINE - self.ahead) % LINE;
                for (line, v) in self.line.iter_mut().zip([&mut left[i], &mut right[i]]) {
                    line[self.at] = *v;
                    *v = line[old] * gain;
                }
                self.at = (self.at + 1) % LINE;
            }
        }
    }
}

/// Sine of a share of a quarter turn.
#[inline]
fn quarter_sine(x: f32) -> f32 {
    let x = x * FRAC_PI_2;
    let y = x * x;
    x * (1.0 - y / 6.0 * (1.0 - y / 20.0 * (1.0 - y / 42.0 * (1.0 - y / 72.0))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(level: f32) -> f32 {
        let mut limiter = Limiter::new(48000.0);
        let mut peak = 0.0f32;
        for q in 0..800 {
            let block: Block = std::array::from_fn(|i| level * (std::f32::consts::TAU * 1000.0 * (q * QUANTUM + i) as f32 / 48000.0).sin());
            let mut out = [block; 2];
            limiter.run(&mut out);
            if q > 700 {
                peak = out[0].iter().fold(peak, |p, v| p.max(v.abs()));
            }
        }
        peak
    }

    #[test]
    fn quiet_sounds_are_only_made_up_and_loud_ones_held() {
        let limiter = Limiter::new(48000.0);
        assert!((settle(0.05) / (0.05 * limiter.makeup()) - 1.0).abs() < 0.01);
        assert!(settle(1.0) < 1.0);
        assert!(settle(4.0) < 1.25, "{}", settle(4.0));
        assert!(settle(1.0) > settle(0.5));
    }

    #[test]
    fn the_quarter_sine_is_a_sine() {
        for i in 0..=100 {
            let x = i as f32 / 100.0;
            assert!((quarter_sine(x) - (x * FRAC_PI_2).sin()).abs() < 5e-6);
        }
    }
}
