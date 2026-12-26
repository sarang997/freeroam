//! A throat: something that buzzes, and hollows above it that favour certain pitches. Animals and people differ only in the
//! numbers.

use super::dsp::{Filter, FilterKind, Random, TAU};

/// Seconds, pitch in hertz, loudness, and how far the mouth is open from 0 to 1.
pub type Say = (f64, f64, f64, f64);
/// Pitch that a hollow favours, how sharply, and its strength.
pub type Formant = (f64, f64, f64);

#[derive(Clone, Copy, Default)]
pub struct Throat<'a> {
    pub open: &'a [Formant],
    /// The same throat with its mouth closed. Without it the mouth stays as it is.
    pub shut: Option<&'a [Formant]>,
    /// Trembling of a bleat: times a second, depth of loudness and depth of pitch.
    pub tremble: Option<(f64, f64, f64)>,
    /// How unevenly one buzz follows another, which is heard as a growl.
    pub grit: f64,
    pub breath: f64,
}

/// Speaks a line. It wraps round the end of a loop when `wrap` is set.
#[allow(clippy::too_many_arguments)]
pub fn speak(out: &mut [f32], rate: f64, r: &Random, at: f64, line: &[Say], gain: f64, throat: Throat, wrap: bool) {
    let Throat { open, shut, tremble, grit, breath } = throat;
    let start = (at * rate).floor() as usize;
    let count = ((line[line.len() - 1].0 - line[0].0) * rate).floor() as usize;
    // Every second hollow answers the other way round, or they would cancel each other between their pitches.
    let hollows = |set: &[Formant]| -> Vec<(Filter, f64)> {
        set.iter().enumerate().map(|(n, &(f, q, g))| (Filter::new(FilterKind::Band, f, q, rate), if n % 2 == 1 { -g } else { g })).collect()
    };
    let mut wide = hollows(open);
    let mut narrow = shut.map(hollows);
    let mut k = 0;
    let (mut phase, mut push, mut odd, mut smooth) = (0.0f64, 1.0, 1.0, 0.0);
    let shake = r.next() * 6.28;
    for i in 0..count {
        let mut place = start + i;
        if place >= out.len() {
            if !wrap {
                return;
            }
            place %= out.len();
        }
        let t = line[0].0 + i as f64 / rate;
        while k < line.len() - 2 && t >= line[k + 1].0 {
            k += 1;
        }
        let (a, b) = (line[k], line[k + 1]);
        let u = ((t - a.0) / (b.0 - a.0).max(1e-6)).min(1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let mut f = a.1 * (b.1 / a.1).powf(s);
        let mut loud = a.2 + (b.2 - a.2) * s;
        if let Some((pace, depth, bend)) = tremble {
            let wave = (TAU * pace * t + shake).sin();
            f *= 1.0 + bend * wave;
            loud *= 1.0 - depth * (0.5 - 0.5 * wave);
        }
        let step = f / rate;
        phase += step * (1.0 + (odd - 1.0) * 0.12);
        if phase >= 1.0 {
            phase -= 1.0;
            push = 1.0 + (r.next() - 0.5) * grit * 1.6;
            odd = if odd == 1.0 { 1.0 - grit * 0.7 } else { 1.0 };
        }
        // The vocal folds open slowly and snap shut, so the buzz is a slope with a sudden drop, rounded off to keep it clean.
        let mut buzz = 1.0 - 2.0 * phase;
        if phase < step {
            buzz -= (1.0 - phase / step).powi(2);
        } else if phase > 1.0 - step {
            buzz += (1.0 - (1.0 - phase) / step).powi(2);
        }
        buzz *= push * odd;
        smooth += (buzz - smooth) * 0.55;
        let source = smooth + (r.next() * 2.0 - 1.0) * breath * (0.35 + 0.65 * phase);
        let mut v = 0.0;
        let mouth = if narrow.is_some() { a.3 + (b.3 - a.3) * s } else { 1.0 };
        for (filter, g) in &mut wide {
            v += filter.run(source) * *g * mouth;
        }
        if let Some(narrow) = &mut narrow {
            for (filter, g) in narrow {
                v += filter.run(source) * *g * (1.0 - mouth);
            }
        }
        out[place] = (f64::from(out[place]) + v * loud * gain) as f32;
    }
}
