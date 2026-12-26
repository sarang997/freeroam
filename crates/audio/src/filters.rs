//! Filters that may be turned while they run.

use std::f32::consts::PI;

use super::param::{Block, Param, QUANTUM};

/// A low-pass whose pitch can move without clicking. Settled, it does the same as a browser's low-pass. It keeps two
/// integrators rather than old samples, which is why it stays calm while it is being turned.
#[derive(Clone, Copy)]
pub struct Lowpass<const EARS: usize> {
    /// In hertz.
    pub frequency: Param,
    damping: f32,
    /// Hertz to the angle that the filter works with, and the highest that it can do.
    scale: f32,
    top: f32,
    set: [f32; 3],
    state: [[f32; 2]; EARS],
}

impl<const EARS: usize> Lowpass<EARS> {
    /// `resonance` is in decibels, as browsers have it.
    pub fn new(frequency: f32, resonance: f32, rate: f32) -> Self {
        let mut it = Self { frequency: Param::new(frequency, 0.5), damping: 10f32.powf(-resonance / 20.0), scale: PI / rate, top: rate * 0.48, set: [0.0; 3], state: [[0.0; 2]; EARS] };
        it.set = it.settings();
        it
    }

    pub fn jump(&mut self, frequency: f32) {
        self.frequency.jump(frequency);
        self.set = self.settings();
    }

    /// Forgets what it has heard.
    pub fn clear(&mut self) {
        self.state = [[0.0; 2]; EARS];
    }

    fn settings(&self) -> [f32; 3] {
        let g = (self.frequency.value().min(self.top) * self.scale).tan();
        let a = 1.0 / (1.0 + g * (g + self.damping));
        [a, g * a, g * g * a]
    }

    pub fn skip(&mut self) {
        if !self.frequency.settled() {
            self.frequency.skip();
            self.set = self.settings();
        }
    }

    pub fn run(&mut self, ears: [&mut Block; EARS]) {
        let from = self.set;
        let mut step = [0.0; 3];
        if !self.frequency.settled() {
            self.frequency.skip();
            self.set = self.settings();
            for n in 0..3 {
                step[n] = (self.set[n] - from[n]) / QUANTUM as f32;
            }
        }
        for (samples, state) in ears.into_iter().zip(&mut self.state) {
            let [mut a, mut b, mut c] = from;
            let [mut one, mut two] = *state;
            for v in samples.iter_mut() {
                let x = *v - two;
                let band = a * one + b * x;
                let low = two + b * one + c * x;
                one = 2.0 * band - one;
                two = 2.0 * low - two;
                *v = low;
                a += step[0];
                b += step[1];
                c += step[2];
            }
            *state = [one, two];
        }
    }
}

/// Lifts or lowers everything above a pitch, by a number of decibels that can move.
#[derive(Clone, Copy)]
pub struct Shelf {
    pub gain: Param,
    /// Cosine of its angle, and how wide its slope is.
    cos: f32,
    wide: f32,
    c: [f32; 5],
    state: [f32; 2],
}

impl Shelf {
    pub fn new(frequency: f32, rate: f32) -> Self {
        let w = 2.0 * PI * frequency / rate;
        let mut it = Self { gain: Param::new(0.0, 1e-3), cos: w.cos(), wide: w.sin() / 2.0 * 2f32.sqrt(), c: [0.0; 5], state: [0.0; 2] };
        it.settle();
        it
    }

    fn settle(&mut self) {
        let a = 10f32.powf(self.gain.value() / 40.0);
        let (cos, slope) = (self.cos, 2.0 * a.sqrt() * self.wide);
        let (more, less) = (a + 1.0, a - 1.0);
        let whole = more - less * cos + slope;
        self.c = [
            a * (more + less * cos + slope) / whole, -2.0 * a * (less + more * cos) / whole, a * (more + less * cos - slope) / whole,
            2.0 * (less - more * cos) / whole, (more - less * cos - slope) / whole,
        ];
    }

    pub fn skip(&mut self) {
        if !self.gain.settled() {
            self.gain.skip();
            self.settle();
        }
    }

    pub fn run(&mut self, samples: &mut Block) {
        self.skip();
        let [b0, b1, b2, a1, a2] = self.c;
        let [mut one, mut two] = self.state;
        for v in samples.iter_mut() {
            let y = b0 * *v + one;
            one = b1 * *v - a1 * y + two;
            two = b2 * *v - a2 * y;
            *v = y;
        }
        self.state = [one, two];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.0;

    /// How much louder a steady tone comes out than it went in, in decibels.
    fn gain(f: f32, mut run: impl FnMut(&mut Block)) -> f32 {
        let (mut sum, mut n) = (0.0f64, 0);
        for q in 0..400 {
            let mut block: Block = std::array::from_fn(|i| (2.0 * PI * f * ((q * QUANTUM + i) as f32 % RATE) / RATE).sin());
            run(&mut block);
            if q >= 100 {
                sum += block.iter().map(|v| f64::from(v * v)).sum::<f64>();
                n += QUANTUM;
            }
        }
        (10.0 * (2.0 * sum / n as f64).log10()) as f32
    }

    /// The same, by the formula that browsers follow.
    fn wanted(b: [f32; 3], a: [f32; 3], f: f32) -> f32 {
        let w = 2.0 * PI * f / RATE;
        let size = |c: [f32; 3]| (c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos()).hypot(c[1] * w.sin() + c[2] * (2.0 * w).sin());
        20.0 * (size(b) / size(a)).log10()
    }

    #[test]
    fn the_low_pass_answers_as_a_browsers_does() {
        for (cut, q) in [(300.0, 0.2), (2600.0, 0.2), (12000.0, 0.3)] {
            let w: f32 = 2.0 * PI * cut / RATE;
            let alpha = w.sin() / (2.0 * 10f32.powf(q / 20.0));
            let b = (1.0 - w.cos()) / 2.0;
            for f in [100.0, 300.0, 1000.0, 5000.0, 15000.0] {
                let mut filter = Lowpass::<1>::new(cut, q, RATE);
                let got = gain(f, |block| filter.run([block]));
                let want = wanted([b, 2.0 * b, b], [1.0 + alpha, -2.0 * w.cos(), 1.0 - alpha], f);
                assert!((got - want).abs() < 0.1 || want < -60.0, "{cut} Hz at {f}: {got} and {want}");
            }
        }
    }

    #[test]
    fn the_shelf_lifts_only_what_is_high() {
        let mut shelf = Shelf::new(1100.0, RATE);
        shelf.gain.jump(3.0);
        shelf.settle();
        assert!(gain(60.0, |b| shelf.run(b)).abs() < 0.1);
        assert!((gain(1100.0, |b| shelf.run(b)) - 1.5).abs() < 0.1);
        assert!((gain(9000.0, |b| shelf.run(b)) - 3.0).abs() < 0.1);
    }

    #[test]
    fn turning_a_filter_does_not_click() {
        let mut filter = Lowpass::<1>::new(18000.0, 0.2, RATE);
        let mut last = 0.0f32;
        let mut largest = 0.0f32;
        for q in 0..200 {
            if q % 20 == 10 {
                filter.frequency.ease(if q % 40 == 10 { 260.0 } else { 18000.0 }, 0.025 * RATE);
            }
            let mut block: Block = std::array::from_fn(|i| (2.0 * PI * 200.0 * (q * QUANTUM + i) as f32 / RATE).sin());
            filter.run([&mut block]);
            for v in block {
                largest = largest.max((v - last).abs());
                last = v;
            }
        }
        // A tone of 200 Hz moves by 0.026 a sample.
        assert!(largest < 0.035, "{largest}");
    }
}
