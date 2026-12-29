//! Engine, torque converter, gearbox and differentials.

use crate::math::clamp;
use crate::tuning::{Lock, TUNING};
use std::f64::consts::PI;

const RPM: f64 = 60.0 / (2.0 * PI);

/// Full-throttle engine torque.
pub fn engine_torque(rpm: f64) -> f64 {
    let curve = &TUNING.engine.torque_curve;
    if rpm <= curve[0].0 {
        return curve[0].1;
    }
    for pair in curve.windows(2) {
        let ((r0, t0), (r1, t1)) = (pair[0], pair[1]);
        if rpm <= r1 {
            return t0 + ((t1 - t0) * (rpm - r0)) / (r1 - r0);
        }
    }
    0.0
}

pub(crate) fn available_torque(rpm: f64, low_range: bool) -> f64 {
    engine_torque(rpm) * if low_range { 1. } else { TUNING.engine.road_torque }
}

/// Overall ratio from the turbine to the wheels, negative in reverse. `direction` is 1 or -1, `gear` counts from 1.
pub fn overall_ratio(gear: u32, direction: i32, low_range: bool) -> f64 {
    let gearbox = &TUNING.transmission;
    let ratio = if direction == 1 { gearbox.ratios[gear as usize - 1] } else { -gearbox.reverse };
    ratio * gearbox.final_drive * if low_range { gearbox.low_range } else { 1.0 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriveOutput {
    /// Torque at each wheel before the locking effects of the differentials.
    pub wheel_torque: f64,
    /// dTorque/dSpeed at each wheel, for the implicit wheel update.
    pub slope: f64,
    pub engine_speed: f64,
}

/// Engine, torque converter and lock-up clutch for one substep of `h` seconds.
///
/// `coupling` 0 leaves the engine idling free, 1 is fully in gear. `locked` tells whether the lock-up clutch is closed.
pub fn step_engine(
    engine_speed: f64,
    mean_wheel_speed: f64,
    throttle: f64,
    ratio: f64,
    coupling: f64,
    locked: bool,
    low_range: bool,
    h: f64,
) -> DriveOutput {
    let engine = &TUNING.engine;
    let gearbox = &TUNING.transmission;
    let rpm = engine_speed * RPM;
    let turbine = mean_wheel_speed * ratio;
    let mut torque = throttle * available_torque(rpm, low_range) - (1.0 - throttle) * (engine.friction_base + engine.friction_per_rpm * rpm);
    if rpm < engine.idle_rpm {
        torque += clamp((engine.idle_rpm - rpm) * 1.2, 0.0, 160.0);
    }

    let mut pump = 0.0;
    let mut output = 0.0;
    let mut slope = 0.0;
    if coupling > 0.0 {
        let speed_ratio = turbine / engine_speed.max(1.0);
        if speed_ratio < 1.0 {
            let sr = speed_ratio.max(-0.5);
            pump = gearbox.converter_capacity * engine_speed * engine_speed * (1.0 - sr * sr * sr);
            output = pump * (1.0 + (gearbox.stall_multiplication - 1.0) * clamp(1.0 - sr / 0.88, 0.0, 1.0));
            slope = 3.2 * gearbox.converter_capacity * engine_speed;
        } else {
            // Overrun: the wheels drag the engine round through the fluid.
            pump = (-1.4 * (turbine - engine_speed)).max(-220.0);
            output = pump;
            slope = 1.4;
        }
        if locked {
            let clutch = clamp(9.0 * (engine_speed - turbine), -gearbox.lockup_torque, gearbox.lockup_torque);
            pump += clutch;
            output += clutch;
            slope += 9.0;
        }
        pump *= coupling;
        output *= coupling;
        slope *= coupling;
    }
    // Losses oppose the flow of power in either direction.
    let efficiency = if output * turbine >= 0.0 { gearbox.efficiency } else { 1.0 / gearbox.efficiency };
    DriveOutput {
        engine_speed: (engine_speed + (h * (torque - pump)) / (engine.inertia + h * slope)).max(40.0),
        wheel_torque: (output * ratio * efficiency) / 4.0,
        slope: (slope * ratio * ratio) / 4.0,
    }
}

/// Torque that a locking differential or coupling moves from the faster side to the slower one.
#[inline]
pub fn lock_torque(faster: f64, slower: f64, lock: &Lock) -> f64 {
    clamp((faster - slower) * lock.slope, -lock.max, lock.max)
}

/// Next gear for the automatic gearbox.
pub fn choose_gear(gear: u32, turbine_speed: f64, throttle: f64, low_range: bool, slipping: bool) -> u32 {
    let gearbox = &TUNING.transmission;
    let rpm = turbine_speed * RPM;
    let top = if low_range { gearbox.low_range_top_gear } else { gearbox.ratios.len() as u32 };
    // Coasting in low range holds the gear, which gives useful engine braking downhill.
    let holding = low_range && throttle == 0.0;
    let up = if holding { 4300.0 } else { 2000.0 + 1850.0 * throttle };
    let down = if holding { 1400.0 } else { 1050.0 + 750.0 * throttle };
    if rpm > up && gear < top && !slipping {
        gear + 1
    } else if gear > top || (rpm < down && gear > 1) {
        gear - 1
    } else {
        gear
    }
}
