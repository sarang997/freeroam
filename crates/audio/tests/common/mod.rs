//! What several of the tests need.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use audio::bank::{all, Sound, SoundId};

/// Every sound by its name, worked out once for all tests of one binary.
pub fn sounds() -> &'static BTreeMap<String, (SoundId, Sound)> {
    static SOUNDS: OnceLock<BTreeMap<String, (SoundId, Sound)>> = OnceLock::new();
    SOUNDS.get_or_init(|| {
        let left = Mutex::new(all());
        let made = Mutex::new(BTreeMap::new());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| loop {
                    let Some(id) = left.lock().unwrap().next() else { break };
                    let sound = id.bake();
                    made.lock().unwrap().insert(id.name(), (id, sound));
                });
            }
        });
        made.into_inner().unwrap()
    })
}

const SIZE: usize = 4096;

/// Power in ten octaves in decibels of the whole, the lowest from 22 to 44 Hz, by adding up the spectra of short windows.
pub fn octaves(samples: &[f32], rate: f64) -> [f64; 10] {
    let mut bands = [0.0; 10];
    for part in samples.chunks(SIZE) {
        let mut re = [0.0f64; SIZE];
        let mut im = [0.0f64; SIZE];
        for (i, &v) in part.iter().enumerate() {
            re[i] = f64::from(v) * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / SIZE as f64).cos());
        }
        fft(&mut re, &mut im);
        for k in 1..SIZE / 2 {
            let band = (k as f64 * rate / SIZE as f64 / 22.1).log2().floor();
            if (0.0..10.0).contains(&band) {
                bands[band as usize] += re[k] * re[k] + im[k] * im[k];
            }
        }
    }
    let whole: f64 = bands.iter().sum();
    bands.map(|v| (10.0 * (v / whole + 1e-12).log10()).max(-90.0))
}

/// A plain transform, on purpose not the one that the crate uses.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-std::f64::consts::TAU * k as f64 / len as f64).sin_cos();
            for i in (0..n).step_by(len) {
                let (a, b) = (i + k, i + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len <<= 1;
    }
}
