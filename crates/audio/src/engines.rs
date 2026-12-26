//! Loops of running engines, one for each speed.

use super::dsp::{filter_loop, level, noise, pink_loop, ring, round, Filter, FilterKind::{Band, High, Low}, Random, Ring, RING, TAU};

/// What makes one engine sound unlike another.
pub struct EngineSpec {
    pub cylinders: usize,
    /// Engine speeds to make loops at. The player blends between neighbours.
    pub speeds: &'static [f64],
    /// Complete engine cycles in each loop. It is the same at every speed, so that loops played together stay in step.
    pub cycles: usize,
    /// Quarter-wave pipe resonance in Hz, how strongly it rings, and where the silencer cuts off.
    pub pipe: f64,
    pub ringing: f64,
    pub silencer: f64,
    /// Length of each pulse compared with a two-litre diesel. Big cylinders take longer to empty.
    pub pulse: f64,
    /// How much of the noise of the gas itself gets out.
    pub rasp: f64,
    /// Loudness of the hammering of combustion and valves, and the pitch of the block compared with a two-litre diesel.
    pub knock: f64,
    pub block: f64,
    /// Loudness of the intake and the fan.
    pub breath: f64,
    /// How uneven the cylinders are.
    pub lope: f64,
}

/// A turbo-diesel that has seen some mountains. It is heard for hours on end, so unlike the original's it hammers less and
/// hums more, and its loops are long enough that nobody hears them come round.
pub const TRUCK_ENGINE: EngineSpec = EngineSpec {
    cylinders: 4, speeds: &[720.0, 1000.0, 1400.0, 1900.0, 2600.0, 3500.0, 4500.0], cycles: 48, pipe: 33.0, ringing: 0.56, silencer: 540.0,
    pulse: 1.12, rasp: 0.34, knock: 0.42, block: 0.86, breath: 0.6, lope: 0.1,
};
pub const LORRY_ENGINE: EngineSpec = EngineSpec {
    cylinders: 6, speeds: &[560.0, 950.0, 1500.0, 2200.0], cycles: 20, pipe: 24.0, ringing: 0.55, silencer: 480.0,
    pulse: 1.35, rasp: 0.6, knock: 1.25, block: 0.68, breath: 0.6, lope: 0.08,
};
pub const JEEP_ENGINE: EngineSpec = EngineSpec {
    cylinders: 4, speeds: &[760.0, 1400.0, 2300.0, 3400.0], cycles: 20, pipe: 37.0, ringing: 0.45, silencer: 700.0,
    pulse: 0.95, rasp: 0.5, knock: 1.1, block: 1.08, breath: 0.4, lope: 0.14,
};
pub const CAR_ENGINE: EngineSpec = EngineSpec {
    cylinders: 4, speeds: &[850.0, 1700.0, 2900.0, 4300.0], cycles: 20, pipe: 46.0, ringing: 0.4, silencer: 760.0,
    pulse: 1.05, rasp: 0.3, knock: 0.22, block: 1.7, breath: 0.6, lope: 0.03,
};
/// One big cylinder that fires every other turn, for the slow thump that carries across a valley.
pub const BIKE_ENGINE: EngineSpec = EngineSpec {
    cylinders: 1, speeds: &[950.0, 1700.0, 2700.0, 4000.0], cycles: 16, pipe: 62.0, ringing: 0.42, silencer: 1300.0,
    pulse: 1.7, rasp: 0.9, knock: 0.3, block: 1.5, breath: 0.25, lope: 0.08,
};

/// Resonances of a two-litre block: Hz, seconds to fade and strength.
const BLOCK: [(f64, f64, f64); 8] = [
    (410.0, 0.0075, 0.8), (760.0, 0.006, 0.9), (1180.0, 0.0042, 1.0), (1690.0, 0.0034, 0.95),
    (2350.0, 0.0026, 0.8), (3150.0, 0.002, 0.6), (4400.0, 0.0015, 0.38), (6100.0, 0.0011, 0.22),
];

/// One cylinder has a slightly different pipe, compression and distance from the ear than the next.
struct Cylinder {
    gas: f64,
    blow: f64,
    late: f64,
    modes: [f64; 8],
}

/// One loop of an engine at a steady speed, and the engine speed at which it plays at its natural rate. Each firing sends a
/// pulse of gas down the exhaust and a hammer blow through the block. The pipe and the block then colour them, which is where
/// the character comes from. `load` runs from 0, on the overrun, to 1, flat out.
pub fn bake_engine(spec: &EngineSpec, wanted: f64, load: f64, rate: f64, seed: u64) -> (Vec<f32>, f64) {
    let &EngineSpec { cylinders, cycles, .. } = spec;
    let r = &Random::new(seed + round(wanted) as u64 * 7 + round(load * 97.0) as u64);
    let length = round((cycles as f64 * 120.0 * rate) / wanted) as usize;
    let per_cycle = length as f64 / cycles as f64;
    let rpm = (cycles as f64 * 120.0 * rate) / length as f64;
    let strength = 0.22 + 0.78 * load;

    let own: Vec<Cylinder> = (0..cylinders)
        .map(|_| Cylinder { gas: 1.0 + r.normal() * spec.lope, blow: 1.0 + r.normal() * 0.16, late: r.between(0.0, 0.0016), modes: std::array::from_fn(|_| r.between(0.65, 1.35)) })
        .collect();
    let mut gas = vec![0.0f32; length];
    let mut jet = vec![0.0f32; length];
    let mut hammer = vec![0.0f32; length];
    // Seconds that the exhaust valve takes to blow down. It is partly a matter of time and partly of crank angle.
    let blowdown = spec.pulse * (0.0007 + 0.0075 * (120.0 / rpm));
    let scale = 1.0 / (blowdown * rate);
    let span = ((9.0 / scale).ceil() as usize).min(length);
    // Every pulse has the same shape: a fast rise, a slower fall, and a weaker pull back as the slug of gas leaves.
    let shape: Vec<f64> = (0..span)
        .map(|i| {
            let x = i as f64 * scale;
            x * (1.0 - x).exp() - 0.36 * (x / 2.6) * (1.0 - x / 2.6).exp()
        })
        .collect();
    for c in 0..cycles {
        for (k, cylinder) in own.iter().enumerate() {
            let fires = ((c as f64 + k as f64 / cylinders as f64) * per_cycle + r.normal() * 0.0022 * per_cycle) / rate;
            let vigour = 1.0 + r.normal() * (0.035 + 0.05 * (1.0 - load));

            let opens = (fires + cylinder.late) * rate + per_cycle * 0.17;
            for (i, shape) in shape.iter().enumerate() {
                let push = cylinder.gas * vigour * strength * shape;
                let at = (opens.floor() as i64 + (i + length) as i64) as usize % length;
                gas[at] = (f64::from(gas[at]) + push) as f32;
                jet[at] = (f64::from(jet[at]) + push.max(0.0)) as f32;
            }

            // Combustion lights with a crack that rings the block. It is loudest at idle, when a diesel lights late and all at once.
            let crack = spec.knock * cylinder.blow * vigour * (0.62 + 0.5 * load) * r.between(0.72, 1.28);
            let lit = fires + length as f64 / rate;
            for (m, &(f, decay, g)) in BLOCK.iter().enumerate() {
                let tilt = 1.0 + (m as f64 - 3.0) * 0.05 * (rpm / 2500.0);
                ring(
                    &mut hammer, rate, lit + r.between(0.0, 0.0002), f * spec.block * r.between(0.985, 1.015), decay / spec.block.sqrt(),
                    crack * g * tilt * cylinder.modes[m] * r.between(0.6, 1.4), Ring { phase: r.next() * 6.28, attack: 0.00015, ..RING },
                );
            }
            // The injector and both valves tick as they shut.
            for (when, g) in [(-0.022, 0.16), (0.23, 0.13), (0.47, 0.12)] {
                ring(&mut hammer, rate, lit + (when * per_cycle) / rate, r.between(3300.0, 5200.0) * spec.block.sqrt(), 0.0009, g * r.between(0.5, 1.3), Ring { phase: r.next() * 6.28, ..RING });
            }
        }
    }

    // Gas rushing past the valve hisses in time with the pulses.
    let hiss = filter_loop(noise(length, r), rate, &[(Band, 1500.0, 0.5)]);
    for i in 0..length {
        gas[i] = (f64::from(gas[i]) + f64::from(hiss[i]) * f64::from(jet[i]) * spec.rasp * 0.55) as f32;
    }

    let pipe = tailpipe(&gas, rate, spec, load);
    let intake = filter_loop(pink_loop(length, r), rate, &[(Band, 340.0, 0.8)]);
    let fan = filter_loop(pink_loop(length, r), rate, &[(Band, 900.0 + rpm * 0.12, 0.5)]);

    let air = spec.breath * (rpm / 4500.0);
    let turns = TAU * cylinders as f64 * cycles as f64;
    let out = (0..length)
        .map(|i| {
            let breathing = 0.55 + 0.45 * ((turns * i as f64) / length as f64).sin();
            let [pipe, hammer, intake, fan] = [pipe[i], hammer[i], intake[i], fan[i]].map(f64::from);
            (pipe * 2.1 + hammer * 0.2 * (0.75 + 0.25 * load) + intake * air * breathing * (0.35 + 1.1 * load) + fan * air * 0.5) as f32
        })
        .collect();
    (level(filter_loop(out, rate, &[(High, 26.0, 0.7)]), 0.16), rpm)
}

/// Sends the pulses down the pipe. The open end throws each one back upside down, and the silencer takes off the edge.
fn tailpipe(gas: &[f32], rate: f64, spec: &EngineSpec, load: f64) -> Vec<f32> {
    let length = gas.len();
    let mut out = Vec::with_capacity(length);
    // A quarter wave fits the pipe, so an echo returns after half a wave.
    let main = round(rate / (spec.pipe * 2.0)).max(8.0) as usize;
    let small = round(main as f64 * 0.137).max(4.0) as usize;
    let mut line = vec![0.0f32; main];
    let mut chamber = vec![0.0f32; small];
    let mut soft = Filter::new(Low, 1500.0, 0.6, rate);
    let mut dull = Filter::new(Low, spec.silencer * (0.75 + 0.55 * load), 0.75, rate);
    let mut duller = Filter::new(Low, spec.silencer * 3.4, 0.6, rate);
    // An open pipe is a poor radiator of low notes, which is why an exhaust growls rather than hums.
    let lean = ((-TAU * 230.0) / rate / spec.pulse).exp();
    let (mut was, mut thin) = (0.0, 0.0);
    // Starts well before the loop does, so that the pipe has settled.
    let early = (length as f64).min(round(rate * 0.6)) as usize;
    for i in length - early..2 * length {
        let at = (i + length) % main;
        let x = f64::from(gas[i % length]);
        let echo = soft.run(f64::from(line[at]));
        let wave = x - echo * spec.ringing;
        line[at] = wave as f32;
        let b = (i + length) % small;
        let boxed = wave + f64::from(chamber[b]) * 0.42;
        chamber[b] = (wave - f64::from(chamber[b]) * 0.3) as f32;
        // What gets past the silencer, plus a little that leaks straight through.
        let y = dull.run(boxed) + duller.run(boxed) * 0.16;
        thin = lean * (thin + y - was);
        was = y;
        if i >= length {
            out.push((thin + y * 0.12) as f32);
        }
    }
    out
}
