//! Loops for everything that rolls, rubs, flows or blows.

use std::f64::consts::PI;

use super::dsp::{filter_loop, level, mix, noise, pink_loop, ring, round, silence, FilterKind::{Band, High, Low}, Random, Ring, Wander, RING, TAU};

/// Stones knocking together. Big ones are rare, loud and low.
fn stones(out: &mut [f32], rate: f64, r: &Random, per_second: f64, size: f64) {
    let seconds = out.len() as f64 / rate;
    let mut n = per_second * seconds;
    while n > 0.0 {
        let s = r.next().powi(5);
        let f = r.ratio(2100.0, 8800.0) / (1.0 + s * 2.6 * size);
        ring(out, rate, r.next() * seconds, f, (0.0006 + s * 0.0035) * r.between(0.7, 1.4), (0.05 + s) * r.between(0.4, 1.0), Ring { phase: r.next() * 6.28, attack: 0.00012, ..RING });
        n -= 1.0;
    }
}

/// Slow driving on gravel, where single stones can be heard.
pub fn gravel_crunch(rate: f64) -> Vec<f32> {
    let r = &Random::new(11);
    let mut out = silence(3.2, rate);
    let n = out.len();
    stones(&mut out, rate, r, 420.0, 1.3);
    let bed = filter_loop(pink_loop(n, r), rate, &[(Band, 1900.0, 0.45)]);
    let swell = Wander::new(14.0, r);
    for ((v, &bed), swell) in out.iter_mut().zip(&bed).zip(swell.steps(n)) {
        *v = (f64::from(*v) * (0.8 + 0.5 * swell) + f64::from(bed) * 0.055) as f32;
    }
    level(filter_loop(out, rate, &[(High, 190.0, 0.7)]), 0.13)
}

/// Fast driving on gravel, where they blur into a roar.
pub fn gravel_roar(rate: f64) -> Vec<f32> {
    let r = &Random::new(12);
    let mut out = silence(2.9, rate);
    let n = out.len();
    stones(&mut out, rate, r, 3600.0, 0.9);
    let low = filter_loop(pink_loop(n, r), rate, &[(Band, 210.0, 0.6)]);
    let body = filter_loop(pink_loop(n, r), rate, &[(Band, 1700.0, 0.4)]);
    let swell = Wander::new(9.0, r);
    for (i, swell) in swell.steps(n).enumerate() {
        out[i] = (f64::from(out[i]) * 0.5 + (f64::from(low[i]) * 0.5 + f64::from(body[i]) * 0.34) * (1.0 + 0.22 * swell)) as f32;
    }
    level(out, 0.15)
}

/// Stones thrown up into the wheel arches and against the floor.
pub fn stone_pings(rate: f64) -> Vec<f32> {
    let r = &Random::new(13);
    let mut out = silence(3.7, rate);
    let seconds = out.len() as f64 / rate;
    for _ in 0..62 {
        let at = r.next() * seconds;
        let g = 0.15 + r.next().powi(3);
        let f = r.ratio(420.0, 1500.0);
        for (k, q, d) in [(1.0, 1.0, 0.012), (2.32, 0.6, 0.008), (4.1, 0.45, 0.005), (6.7, 0.3, 0.003)] {
            ring(&mut out, rate, at, f * k, d * r.between(0.7, 1.5), g * q, Ring { phase: r.next() * 6.28, ..RING });
        }
    }
    level(out, 0.07)
}

/// Air and rubber on tarmac.
pub fn tarmac_roar(rate: f64) -> Vec<f32> {
    let r = &Random::new(14);
    let out = pink_loop(round(3.1 * rate) as usize, r);
    let n = out.len();
    let grit = filter_loop(noise(n, r), rate, &[(Band, 2900.0, 0.5)]);
    let rumble = filter_loop(pink_loop(n, r), rate, &[(Band, 95.0, 0.8)]);
    let mut out = filter_loop(out, rate, &[(Band, 780.0, 0.55)]);
    let swell = Wander::new(7.0, r);
    for (i, swell) in swell.steps(n).enumerate() {
        out[i] = ((f64::from(out[i]) + f64::from(grit[i]) * 0.05 + f64::from(rumble[i]) * 0.75) * (1.0 + 0.1 * swell)) as f32;
    }
    level(out, 0.14)
}

/// Speed in m/s at which the hum of the tread plays at its natural rate.
pub const TREAD_SPEED: f64 = 12.0;

/// The hum of chunky tyres over four turns of the wheel. Blocks of uneven length keep it from turning into one pure note.
pub fn tread_hum(rate: f64) -> Vec<f32> {
    let r = &Random::new(15);
    let mut out = silence((2.0 * PI * 0.42 * 4.0) / TREAD_SPEED, rate);
    let turn = out.len() as f64 / rate / 4.0;
    let lengths: [f64; 27] = std::array::from_fn(|i| [1.0, 1.16, 0.88, 1.08][(i * 7) % 4] * r.between(0.97, 1.03));
    let total: f64 = lengths.iter().sum();
    for _ in 0..4 {
        let start = r.next() * turn;
        let g = r.between(0.8, 1.1);
        for t in 0..4 {
            let mut place = 0.0;
            for l in lengths {
                let at = start + (f64::from(t) + place / total) * turn;
                ring(&mut out, rate, at, 205.0 * r.between(0.97, 1.03), 0.0052, g, Ring { attack: 0.0016, ..RING });
                ring(&mut out, rate, at, 540.0 * r.between(0.9, 1.1), 0.0022, g * 0.5, Ring { attack: 0.0006, ..RING });
                ring(&mut out, rate, at + 0.0007, 1250.0 * r.between(0.85, 1.15), 0.001, g * 0.22, Ring { phase: r.next() * 6.28, ..RING });
                place += l;
            }
        }
    }
    level(filter_loop(out, rate, &[(High, 60.0, 0.7)]), 0.13)
}

/// Grass and dry earth brushing past.
pub fn grass_swish(rate: f64) -> Vec<f32> {
    let r = &Random::new(16);
    let mut out = silence(3.3, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let hiss = filter_loop(noise(n, r), rate, &[(Band, 3600.0, 0.5)]);
    let thud = filter_loop(pink_loop(n, r), rate, &[(Band, 140.0, 0.7)]);
    let mut strokes = vec![0.0f32; n];
    for _ in 0..150 {
        let at = (r.next() * n as f64) as usize;
        let span = round(r.between(0.02, 0.09) * rate) as usize;
        let g = 0.3 + r.next().powi(2);
        for i in 0..span {
            let v = &mut strokes[(at + i) % n];
            *v = (f64::from(*v) + g * ((PI * i as f64) / span as f64).sin().powi(2)) as f32;
        }
    }
    for i in 0..n {
        out[i] = (f64::from(hiss[i]) * (0.1 + f64::from(strokes[i]) * 0.55) + f64::from(thud[i]) * 0.8) as f32;
    }
    for _ in 0..40 {
        ring(&mut out, rate, r.next() * seconds, r.ratio(700.0, 2600.0), 0.0014, 0.12 * r.next(), Ring { phase: r.next() * 6.0, ..RING });
    }
    level(out, 0.12)
}

/// A bubble rises in pitch as it closes.
fn bubble(out: &mut [f32], rate: f64, at: f64, f: f64, g: f64, r: &Random) {
    ring(out, rate, at, f, (0.9 + 2.4 * r.next()) / f.powf(0.72) / 1.4, g, Ring { bend: r.between(1.5, 9.0), attack: 0.0012, ..RING });
}

/// Wheels working through mud: wet slaps, sucking and bubbles.
pub fn mud_squelch(rate: f64) -> Vec<f32> {
    let r = &Random::new(17);
    let mut out = silence(3.4, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let wet = filter_loop(noise(n, r), rate, &[(Band, 640.0, 0.8), (Low, 2600.0, 0.7)]);
    let mut pull = vec![0.0f32; n];
    for _ in 0..34 {
        let at = (r.next() * n as f64) as usize;
        let span = round(r.between(0.05, 0.2) * rate) as usize;
        let g = 0.25 + r.next();
        for i in 0..span {
            let t = i as f64 / span as f64;
            let v = &mut pull[(at + i) % n];
            *v = (f64::from(*v) + g * t.powf(0.6) * (1.0 - t) * 3.0) as f32;
        }
    }
    for i in 0..n {
        out[i] = (f64::from(wet[i]) * (0.12 + f64::from(pull[i]))) as f32;
    }
    for _ in 0..260 {
        bubble(&mut out, rate, r.next() * seconds, r.ratio(170.0, 900.0), 0.28 * r.next().powi(2), r);
    }
    level(out, 0.13)
}

/// Wheels ploughing through water.
pub fn water_splash(rate: f64) -> Vec<f32> {
    let r = &Random::new(18);
    let mut out = silence(3.6, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let spray = filter_loop(noise(n, r), rate, &[(Band, 2100.0, 0.35)]);
    let surge = Wander::new(16.0, r);
    let deep = filter_loop(pink_loop(n, r), rate, &[(Band, 330.0, 0.6)]);
    for (i, surge) in surge.steps(n).enumerate() {
        let s = 1.0 + 0.42 * surge;
        out[i] = (f64::from(spray[i]) * 0.5 * s * s + f64::from(deep[i]) * 0.7 * s) as f32;
    }
    for _ in 0..1500 {
        bubble(&mut out, rate, r.next() * seconds, r.ratio(420.0, 3600.0), 0.16 * r.next().powi(3), r);
    }
    level(out, 0.14)
}

/// A mountain stream: thousands of bubbles over a quiet rush.
pub fn creek(rate: f64) -> Vec<f32> {
    let r = &Random::new(19);
    let mut out = silence(7.3, rate);
    let n = out.len();
    let seconds = n as f64 / rate;
    let rush = filter_loop(pink_loop(n, r), rate, &[(Band, 720.0, 0.35)]);
    let hiss = filter_loop(noise(n, r), rate, &[(Band, 4200.0, 0.4)]);
    let swell = Wander::new(5.0, r);
    for (i, swell) in swell.steps(n).enumerate() {
        out[i] = (f64::from(rush[i]) * 0.42 * (1.0 + 0.24 * swell) + f64::from(hiss[i]) * 0.035) as f32;
    }
    // Water falls over the same few stones, so it keeps coming back to the same few pitches.
    let places: [(f64, f64, f64); 13] = std::array::from_fn(|_| (r.ratio(360.0, 1900.0), r.next() * seconds, r.between(0.3, 1.6)));
    for _ in 0..4600 {
        let (f, when, spread) = places[r.below(places.len())];
        let at = (when + r.normal() * spread + seconds * 4.0) % seconds;
        bubble(&mut out, rate, at, f * 2f64.powf(r.normal() * 0.42), 0.24 * r.next().powf(3.5), r);
    }
    level(out, 0.12)
}

/// Air over the bodywork at speed.
pub fn wind_rush(rate: f64) -> Vec<f32> {
    let r = &Random::new(20);
    let out = pink_loop(round(5.3 * rate) as usize, r);
    let n = out.len();
    let mut out = filter_loop(out, rate, &[(Low, 620.0, 0.6)]);
    let edge = filter_loop(noise(n, r), rate, &[(Band, 1500.0, 0.9)]);
    let gust = Wander::new(8.0, r);
    for (i, gust) in gust.steps(n).enumerate() {
        out[i] = ((f64::from(out[i]) + f64::from(edge[i]) * 0.05) * (1.0 + 0.28 * gust)) as f32;
    }
    level(out, 0.13)
}

/// Wind in the pines, a long way off and close by.
pub fn pine_wind(rate: f64) -> Vec<f32> {
    let r = &Random::new(21);
    let n = round(11.3 * rate) as usize;
    let mut out = vec![0.0f32; n];
    for (f, q, g, turns) in [(260.0, 0.7, 0.55, 3.0), (620.0, 0.8, 0.9, 4.0), (1250.0, 0.7, 0.8, 5.0), (2700.0, 0.6, 0.42, 7.0)] {
        let band = filter_loop(pink_loop(n, r), rate, &[(Band, f, q)]);
        let swell = Wander::new(turns, r);
        for (i, swell) in swell.steps(n).enumerate() {
            let force = (0.55 + 0.42 * swell).max(0.1);
            out[i] = (f64::from(out[i]) + f64::from(band[i]) * g * force * force.sqrt()) as f32;
        }
    }
    level(out, 0.11)
}

/// Everything on the roof rack, shaken.
pub fn rattle(rate: f64) -> Vec<f32> {
    let r = &Random::new(22);
    let mut out = silence(2.7, rate);
    let seconds = out.len() as f64 / rate;
    let things: [(&[f64], f64, f64, usize); 4] = [
        (&[1370.0, 2210.0, 3480.0, 5120.0], 0.011, 0.5, 34), (&[820.0, 1290.0, 2060.0], 0.007, 0.6, 26),
        (&[230.0, 395.0, 610.0], 0.016, 0.9, 20), (&[2750.0, 4300.0, 6900.0], 0.005, 0.3, 60),
    ];
    for (f, d, g, n) in things {
        for _ in 0..n {
            let at = r.next() * seconds;
            let hit = g * (0.2 + r.next().powi(2));
            // Loose things bounce: a knock, then smaller ones closer together.
            let (mut t, mut gap, mut strength) = (at, r.between(0.018, 0.05), hit);
            for _ in 0..4 {
                for &v in f {
                    ring(&mut out, rate, t, v * r.between(0.985, 1.015), d * r.between(0.7, 1.3), (strength * r.between(0.4, 1.0)) / f.len() as f64, Ring { phase: r.next() * 6.28, ..RING });
                }
                t += gap;
                gap *= 0.62;
                strength *= 0.5;
            }
        }
    }
    level(out, 0.09)
}

/// Rubber sliding on tarmac. It sticks and slips hundreds of times a second, and each tyre at its own pitch.
pub fn squeal(rate: f64) -> Vec<f32> {
    let r = &Random::new(23);
    let n = round(1.9 * rate) as usize;
    let mut out = vec![0.0f32; n];
    for (base, g) in [(590.0, 1.0), (668.0, 0.75)] {
        let cycles = round((base * n as f64) / rate);
        let drift = Wander::new(9.0, r);
        let shiver = Wander::new(52.0, r);
        let bite = Wander::new(23.0, r);
        for (i, ((drift, shiver), bite)) in drift.steps(n).zip(shiver.steps(n)).zip(bite.steps(n)).enumerate() {
            let t = i as f64 / n as f64;
            let angle = TAU * cycles * t + drift * 5.5 + shiver * 0.65;
            let a = g * (0.72 + 0.28 * bite);
            let tone = angle.sin() + 0.62 * (2.0 * angle + 0.6).sin() + 0.42 * (3.0 * angle + 1.9).sin() + 0.2 * (4.0 * angle).sin() + 0.13 * (5.0 * angle + 2.6).sin();
            out[i] = (f64::from(out[i]) + a * tone) as f32;
        }
    }
    let scrub = filter_loop(noise(n, r), rate, &[(Band, 1500.0, 0.6)]);
    mix(&mut out, &scrub, 1.7);
    level(out, 0.12)
}

/// The winch: a small motor working hard through a lot of gears, with the rope creaking onto the drum.
pub fn winch(rate: f64) -> Vec<f32> {
    let r = &Random::new(24);
    let n = round(2.4 * rate) as usize;
    let mut out = vec![0.0f32; n];
    let labour = Wander::new(6.0, r);
    for (f, g, wobble) in [(96.0, 0.5, 0.5), (192.0, 0.42, 0.9), (768.0, 0.42, 2.6), (1536.0, 0.2, 5.0), (2304.0, 0.12, 7.0), (311.0, 0.2, 1.0)] {
        let cycles = round((f * n as f64) / rate);
        for (i, labour) in labour.steps(n).enumerate() {
            let t = i as f64 / n as f64;
            let tone = g * (TAU * cycles * t + labour * wobble).sin() * (0.8 + 0.2 * (TAU * round(cycles / 8.0) * t).sin());
            out[i] = (f64::from(out[i]) + tone) as f32;
        }
    }
    mix(&mut out, &filter_loop(noise(n, r), rate, &[(Band, 1900.0, 0.5)]), 0.32);
    for _ in 0..7 {
        ring(&mut out, rate, r.next() * 2.4, r.ratio(260.0, 520.0), 0.05, 0.5 * r.next(), Ring { bend: r.between(-3.0, 3.0), attack: 0.02, ..RING });
    }
    level(out, 0.12)
}

/// Cloth snapping in the wind.
pub fn flags(rate: f64) -> Vec<f32> {
    let r = &Random::new(25);
    let n = round(4.1 * rate) as usize;
    let mut cloth = filter_loop(noise(n, r), rate, &[(Band, 900.0, 0.5)]);
    let mut beat = vec![0.0f32; n];
    for _ in 0..88 {
        let at = (r.next() * n as f64) as usize;
        let span = round(r.between(0.012, 0.05) * rate) as usize;
        let g = 0.15 + r.next().powi(3);
        for i in 0..span {
            let v = &mut beat[(at + i) % n];
            *v = (f64::from(*v) + g * ((-4.0 * i as f64) / span as f64).exp() * (i as f64 / 30.0).min(1.0)) as f32;
        }
    }
    for (v, &beat) in cloth.iter_mut().zip(&beat) {
        *v = (f64::from(*v) * (0.05 + f64::from(beat))) as f32;
    }
    level(cloth, 0.08)
}

/// Crickets in warm grass. Each one saws at its own pace.
pub fn crickets(rate: f64) -> Vec<f32> {
    let r = &Random::new(26);
    let mut out = silence(6.1, rate);
    let seconds = out.len() as f64 / rate;
    for who in 0..7 {
        let f = r.ratio(3900.0, 5600.0);
        let chirps = round(seconds * r.between(1.6, 2.9)) as usize;
        let loud = 0.25 + r.next().powi(2);
        let start = r.next() * seconds;
        for c in 0..chirps {
            if r.next() < 0.14 {
                continue;
            }
            for p in 0..3 + who % 3 {
                let at = start + ((c as f64 + r.normal() * 0.03) * seconds) / chirps as f64 + f64::from(p) * 0.019;
                ring(&mut out, rate, at, f * r.between(0.996, 1.004), 0.0042, loud, Ring { attack: 0.004, ..RING });
            }
        }
    }
    level(out, 0.05)
}

/// Lunch at the dhaba: fat spitting on the griddle, steel plates and ladles.
pub fn kitchen(rate: f64) -> Vec<f32> {
    let r = &Random::new(27);
    let n = round(8.7 * rate) as usize;
    let seconds = n as f64 / rate;
    let mut out = filter_loop(noise(n, r), rate, &[(Band, 5200.0, 0.5)]);
    let heat = Wander::new(5.0, r);
    for (v, heat) in out.iter_mut().zip(heat.steps(n)) {
        *v = (f64::from(*v) * (0.085 * (1.0 + 0.5 * heat))) as f32;
    }
    for _ in 0..900 {
        ring(&mut out, rate, r.next() * seconds, r.ratio(2600.0, 8800.0), 0.0006, 0.3 * r.next().powi(3), Ring { phase: r.next() * 6.0, ..RING });
    }
    for _ in 0..15 {
        let (at, f, g) = (r.next() * seconds, r.ratio(1250.0, 3100.0), 0.1 + 0.3 * r.next().powi(2));
        for (k, d, a) in [(1.0, 0.09, 1.0), (2.71, 0.06, 0.6), (5.15, 0.035, 0.35), (1.06, 0.08, 0.5)] {
            ring(&mut out, rate, at, f * k, d, g * a, Ring { phase: r.next() * 6.0, ..RING });
        }
    }
    for _ in 0..12 {
        ring(&mut out, rate, r.next() * seconds, r.ratio(240.0, 460.0), 0.018, 0.3 * r.next(), Ring { phase: 1.0, ..RING });
    }
    level(out, 0.07)
}

/// Soft motor harmonics and a band of rushing liquid, periodic over two seconds.
pub fn pump(rate: f64) -> Vec<f32> {
    let n = round(2. * rate) as usize;
    let mut out = filter_loop(noise(n, &Random::new(423)), rate, &[(Band, 690., 0.86)]);
    for (i, v) in out.iter_mut().enumerate() {
        let t = TAU * i as f64 / n as f64;
        let hum = (199. * t).sin() + 0.35 * (398. * t).sin();
        *v += (0.16 * hum * (1. + 0.08 * (13. * t).sin())) as f32;
    }
    level(out, 0.1)
}
