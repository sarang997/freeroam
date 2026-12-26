//! How the valley and the tunnel answer back. Both echoes are played in full, sample for sample, but at half the rate of the
//! device: nothing in them reaches higher than that, and it is four times less work.
//!
//! The first few milliseconds of an echo are added up directly, so it comes without any delay. The rest is cut into pieces
//! that are multiplied as spectra, once for every block of input.

use std::f32::consts::PI;

use super::library::{Echo, Library, ECHO_RATE};
use super::param::{Block, Param, QUANTUM};

/// Samples in a block, and in the spectrum of two of them.
const BLOCK: usize = 256;
const SPAN: usize = BLOCK * 2;
/// Different pitches in a spectrum of real samples, made up to a number that suits the processor.
const BINS: usize = BLOCK + 8;
/// What is left of an echo when so little of its energy is still to come is left out.
const INAUDIBLE: f64 = 2e-6;

/// Real and imaginary parts, side by side, so that several can be done at once.
#[derive(Clone)]
struct Spectrum {
    re: [f32; BINS],
    im: [f32; BINS],
}

const NOTHING: Spectrum = Spectrum { re: [0.0; BINS], im: [0.0; BINS] };

struct Fourier {
    turns: Box<[(f32, f32)]>,
    order: Box<[u16]>,
}

impl Fourier {
    fn new() -> Self {
        let turns = (0..BLOCK).map(|k| (-2.0 * PI * k as f32 / SPAN as f32).sin_cos()).map(|(s, c)| (c, s)).collect();
        let bits = SPAN.trailing_zeros();
        Self { turns, order: (0..SPAN).map(|i| (i.reverse_bits() >> (usize::BITS - bits)) as u16).collect() }
    }

    fn run(&self, re: &mut [f32; SPAN], im: &mut [f32; SPAN]) {
        for (i, &j) in self.order.iter().enumerate() {
            let j = j as usize;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < SPAN {
            let stride = BLOCK / half;
            for (re, im) in re.chunks_exact_mut(half * 2).zip(im.chunks_exact_mut(half * 2)) {
                let (re0, re1) = re.split_at_mut(half);
                let (im0, im1) = im.split_at_mut(half);
                for k in 0..half {
                    let (c, s) = self.turns[k * stride];
                    let (x, y) = (re1[k] * c - im1[k] * s, re1[k] * s + im1[k] * c);
                    (re1[k], im1[k]) = (re0[k] - x, im0[k] - y);
                    re0[k] += x;
                    im0[k] += y;
                }
            }
            half *= 2;
        }
    }

    /// The spectrum of real samples.
    fn forward(&self, samples: &[f32; SPAN]) -> Spectrum {
        let (mut re, mut im) = (*samples, [0.0; SPAN]);
        self.run(&mut re, &mut im);
        let mut out = NOTHING;
        out.re[..=BLOCK].copy_from_slice(&re[..=BLOCK]);
        out.im[..=BLOCK].copy_from_slice(&im[..=BLOCK]);
        out
    }

    /// Both ears at once: one goes through as the real part, and the other as the imaginary part.
    fn back(&self, [left, right]: &[Spectrum; 2], out: &mut [[f32; BLOCK]; 2]) {
        let (mut re, mut im) = ([0.0; SPAN], [0.0; SPAN]);
        for k in 0..=BLOCK {
            // The other way round, which turns a forward transform into a backward one.
            re[(SPAN - k) % SPAN] = left.re[k] - right.im[k];
            im[(SPAN - k) % SPAN] = left.im[k] + right.re[k];
            if k > 0 && k < BLOCK {
                re[k] = left.re[k] + right.im[k];
                im[k] = right.re[k] - left.im[k];
            }
        }
        self.run(&mut re, &mut im);
        let scale = 1.0 / SPAN as f32;
        for i in 0..BLOCK {
            out[0][i] = re[BLOCK + i] * scale;
            out[1][i] = im[BLOCK + i] * scale;
        }
    }
}

struct Room {
    /// The start of the echo for each ear, last sample first.
    head: [[f32; BLOCK]; 2],
    /// The rest of it, piece by piece.
    pieces: Box<[[Spectrum; 2]]>,
    /// What the pieces give for the block that is being heard.
    tail: [[f32; BLOCK]; 2],
    gain: Param,
}

impl Room {
    fn new(echo: &Echo, rate: f64, fourier: &Fourier) -> Self {
        let ears = [at_rate(&echo[0], rate), at_rate(&echo[1], rate)];
        let power = |i: usize| f64::from(ears[0][i]).powi(2) + f64::from(ears[1][i]).powi(2);
        let mut length = ears[0].len();
        let whole: f64 = (0..length).map(power).sum();
        let mut left = 0.0;
        while left + power(length - 1) < whole * INAUDIBLE {
            left += power(length - 1);
            length -= 1;
        }
        let piece = |ear: &[f32], p: usize| {
            let mut samples = [0.0; SPAN];
            for (to, from) in samples.iter_mut().zip(ear[..length].iter().skip(p * BLOCK).take(BLOCK)) {
                *to = *from;
            }
            samples
        };
        let head = [0, 1].map(|e| std::array::from_fn(|i| piece(&ears[e], 0)[BLOCK - 1 - i]));
        let pieces = (1..length.div_ceil(BLOCK)).map(|p| [0, 1].map(|e| fourier.forward(&piece(&ears[e], p)))).collect();
        Self { head, pieces, tail: [[0.0; BLOCK]; 2], gain: Param::level(0.0) }
    }
}

/// The echo at another rate. More samples would add up to a louder one, so each is made smaller.
fn at_rate(ear: &[f32], rate: f64) -> Vec<f32> {
    if rate == ECHO_RATE {
        return ear.to_vec();
    }
    let step = ECHO_RATE / rate;
    (0..((ear.len() - 1) as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let k = at as usize;
            ((f64::from(ear[k]) + (f64::from(ear[k + 1]) - f64::from(ear[k])) * (at - k as f64)) * step) as f32
        })
        .collect()
}

/// Taps on one side of the filter that goes with a change of rate, not counting those that are nothing.
const SIDE: usize = 6;
const REACH: usize = SIDE * 2;

fn taps() -> [f32; SIDE] {
    let ideal: [f32; SIDE] = std::array::from_fn(|k| {
        let n = (2 * k + 1) as f32;
        let x = PI * n / 2.0;
        x.sin() / x * 0.5 * (0.42 + 0.5 * (PI * n / REACH as f32).cos() + 0.08 * (2.0 * PI * n / REACH as f32).cos())
    });
    // What is steady has to come through at full strength.
    let sum: f32 = ideal.iter().sum();
    ideal.map(|v| v * 0.25 / sum)
}

/// Halves the rate.
struct Halver {
    taps: [f32; SIDE],
    past: [f32; REACH * 2],
}

impl Halver {
    /// `samples` holds twice as many samples before as afterwards.
    fn run(&mut self, samples: &mut [f32], count: usize) {
        let mut line = [0.0; REACH * 2 + QUANTUM];
        line[..REACH * 2].copy_from_slice(&self.past);
        line[REACH * 2..REACH * 2 + count].copy_from_slice(&samples[..count]);
        for i in 0..count / 2 {
            let mid = REACH + 2 * i + 1;
            let mut v = line[mid] * 0.5;
            for (k, tap) in self.taps.iter().enumerate() {
                v += tap * (line[mid - 2 * k - 1] + line[mid + 2 * k + 1]);
            }
            samples[i] = v;
        }
        self.past.copy_from_slice(&line[count..count + REACH * 2]);
    }
}

/// Doubles the rate.
struct Doubler {
    taps: [f32; SIDE],
    past: [f32; REACH],
}

impl Doubler {
    fn run(&mut self, samples: &mut [f32], count: usize) {
        let mut line = [0.0; REACH + QUANTUM];
        line[..REACH].copy_from_slice(&self.past);
        line[REACH..REACH + count].copy_from_slice(&samples[..count]);
        for i in 0..count {
            let at = SIDE - 1 + i;
            let mut v = 0.0;
            for (k, tap) in self.taps.iter().enumerate() {
                v += tap * (line[at - k] + line[at + 1 + k]);
            }
            samples[2 * i] = line[at];
            samples[2 * i + 1] = v * 2.0;
        }
        self.past.copy_from_slice(&line[count..count + REACH]);
    }
}

pub struct Rooms {
    fourier: Fourier,
    valley: Room,
    tunnel: Room,
    /// Changes of rate on the way in and on the way out, the last one first.
    down: Vec<Halver>,
    up: Vec<[Doubler; 2]>,
    /// The last block of input and the one that is coming in.
    line: [f32; SPAN],
    filled: usize,
    /// Spectra of the input, the newest at `newest`.
    past: Box<[Spectrum]>,
    newest: usize,
    /// Samples since anything last came in.
    quiet: usize,
    rate: f32,
}

impl Rooms {
    pub fn new(library: &Library, rate: u32) -> Self {
        let mut halvings = 0;
        while f64::from(rate) / f64::from(2 << halvings) > 21000.0 {
            halvings += 1;
        }
        let low = f64::from(rate) / f64::from(1 << halvings);
        let fourier = Fourier::new();
        let (valley, tunnel) = (Room::new(&library.valley, low, &fourier), Room::new(&library.tunnel, low, &fourier));
        let taps = taps();
        let most = valley.pieces.len().max(tunnel.pieces.len());
        Self {
            fourier, valley, tunnel,
            down: (0..halvings).map(|_| Halver { taps, past: [0.0; REACH * 2] }).collect(),
            up: (0..halvings).map(|_| [0, 1].map(|_| Doubler { taps, past: [0.0; REACH] })).collect(),
            line: [0.0; SPAN], filled: 0, past: vec![NOTHING; most].into(), newest: 0, quiet: usize::MAX / 2, rate: low as f32,
        }
    }

    /// Sets how loud the valley and the tunnel answer.
    pub fn ease(&mut self, valley: f32, tunnel: f32, seconds: f32) {
        self.valley.gain.ease(valley, seconds * self.rate);
        self.tunnel.gain.ease(tunnel, seconds * self.rate);
    }

    /// Adds what comes back of `input` to both ears.
    pub fn run(&mut self, input: &Block, out: &mut [Block; 2]) {
        let heard = input.iter().any(|v| v.abs() > 1e-7);
        self.quiet = if heard { 0 } else { self.quiet.saturating_add(QUANTUM) };
        // Once the last echo has died away there is nothing to do until the next sound.
        if self.quiet > ((self.past.len() + 3) * BLOCK) << self.down.len() {
            for room in [&mut self.valley, &mut self.tunnel] {
                room.gain.skip();
            }
            return;
        }
        let mut samples = *input;
        let mut count = QUANTUM;
        for halver in &mut self.down {
            halver.run(&mut samples, count);
            count /= 2;
        }
        let from = BLOCK + self.filled;
        self.line[from..from + count].copy_from_slice(&samples[..count]);

        let mut ears = [[0.0; QUANTUM]; 2];
        for room in [&mut self.valley, &mut self.tunnel] {
            if room.gain.silent() {
                continue;
            }
            let mut gains = [0.0; QUANTUM];
            room.gain.run(&mut gains[..count]);
            for ((ear, head), tail) in ears.iter_mut().zip(&room.head).zip(&room.tail) {
                for i in 0..count {
                    let direct = dot(head, &self.line[from + i + 1 - BLOCK..from + i + 1]);
                    ear[i] += gains[i] * (direct + tail[self.filled + i]);
                }
            }
        }
        self.filled += count;
        if self.filled == BLOCK {
            self.turn();
        }
        let mut n = count;
        for pair in &mut self.up {
            for (doubler, ear) in pair.iter_mut().zip(&mut ears) {
                doubler.run(ear, n);
            }
            n *= 2;
        }
        for (out, ear) in out.iter_mut().zip(&ears) {
            for (v, ear) in out.iter_mut().zip(ear) {
                *v += ear;
            }
        }
    }

    /// A block is complete: works out what is still to be heard of it, and of all before it, in the next one.
    fn turn(&mut self) {
        self.newest = (self.newest + self.past.len() - 1) % self.past.len();
        self.past[self.newest] = self.fourier.forward(&self.line);
        self.line.copy_within(BLOCK.., 0);
        self.filled = 0;
        let (late, early) = self.past.split_at(self.newest);
        for room in [&mut self.valley, &mut self.tunnel] {
            if room.gain.silent() {
                room.tail = [[0.0; BLOCK]; 2];
                continue;
            }
            let mut sum = [NOTHING; 2];
            for (past, piece) in early.iter().chain(late).zip(&room.pieces) {
                for (sum, piece) in sum.iter_mut().zip(piece) {
                    gather(sum, past, piece);
                }
            }
            self.fourier.back(&sum, &mut room.tail);
        }
    }
}

fn dot(a: &[f32; BLOCK], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 16];
    for (a, b) in a.chunks_exact(16).zip(b.chunks_exact(16)) {
        for n in 0..16 {
            lanes[n] += a[n] * b[n];
        }
    }
    lanes.iter().sum()
}

/// Adds one spectrum, coloured by another.
fn gather(sum: &mut Spectrum, a: &Spectrum, b: &Spectrum) {
    for k in 0..BINS {
        sum.re[k] += a.re[k] * b.re[k] - a.im[k] * b.im[k];
        sum.im[k] += a.re[k] * b.im[k] + a.im[k] * b.re[k];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room of plain numbers, played at the rate that it is made for.
    fn rooms(valley: Echo) -> Rooms {
        let fourier = Fourier::new();
        let tunnel = Room::new(&valley, ECHO_RATE, &fourier);
        let valley = Room::new(&valley, ECHO_RATE, &fourier);
        let past = vec![NOTHING; valley.pieces.len()].into();
        Rooms { fourier, valley, tunnel, down: Vec::new(), up: Vec::new(), line: [0.0; SPAN], filled: 0, past, newest: 0, quiet: usize::MAX / 2, rate: ECHO_RATE as f32 }
    }

    #[test]
    fn an_echo_is_the_plain_sum_of_all_that_came_before() {
        let r = crate::dsp::Random::new(9);
        let echo = [0, 1].map(|_| (0..1900).map(|i| (r.next() - 0.5) as f32 * (-(i as f32) / 700.0).exp()).collect::<Vec<_>>());
        let mut rooms = rooms(echo.clone());
        rooms.ease(1.0, 0.0, 0.0);
        let input: Vec<f32> = (0..QUANTUM * 60).map(|_| (r.next() - 0.5) as f32).collect();
        for (q, part) in input.chunks_exact(QUANTUM).enumerate() {
            let mut out = [[0.0; QUANTUM]; 2];
            rooms.run(part.try_into().unwrap(), &mut out);
            for e in 0..2 {
                for i in 0..QUANTUM {
                    let now = q * QUANTUM + i;
                    let want: f32 = echo[e].iter().take(now + 1).enumerate().map(|(t, h)| h * input[now - t]).sum();
                    assert!((out[e][i] - want).abs() < 2e-3, "ear {e}, sample {now}: {} and {want}", out[e][i]);
                }
            }
        }
    }

    #[test]
    fn a_change_of_rate_and_back_leaves_low_notes_alone() {
        let taps = taps();
        let (mut down, mut up) = (Halver { taps, past: [0.0; REACH * 2] }, Doubler { taps, past: [0.0; REACH] });
        for (f, least, most) in [(200.0, 0.99, 1.01), (4000.0, 0.95, 1.01), (20000.0, 0.0, 0.05)] {
            let mut peak = 0.0f32;
            for q in 0..40 {
                let mut block: Block = std::array::from_fn(|i| (2.0 * PI * f * (q * QUANTUM + i) as f32 / 48000.0).sin());
                down.run(&mut block, QUANTUM);
                up.run(&mut block, QUANTUM / 2);
                if q > 20 {
                    peak = block.iter().fold(peak, |p, v| p.max(v.abs()));
                }
            }
            assert!(peak >= least && peak <= most, "{f} Hz comes back as {peak}");
        }
    }
}
