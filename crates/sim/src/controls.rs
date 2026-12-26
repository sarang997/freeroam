//! What a driver asks for.

use crate::math::clamp;

/// One tick of driver intent. Plain data, so it can be recorded, replayed and sent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlInput {
    /// 0 to 1.
    pub throttle: f64,
    /// 0 to 1. Becomes reverse throttle once the truck has nearly stopped.
    pub brake: f64,
    /// -1 is full right, +1 is full left.
    pub steer: f64,
    pub handbrake: bool,
    pub low_range: bool,
}

pub const NEUTRAL_INPUT: ControlInput = ControlInput { throttle: 0.0, brake: 0.0, steer: 0.0, handbrake: false, low_range: false };

fn finite(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

pub fn sanitize_input(input: &ControlInput) -> ControlInput {
    ControlInput {
        throttle: clamp(finite(input.throttle), 0.0, 1.0),
        brake: clamp(finite(input.brake), 0.0, 1.0),
        steer: clamp(finite(input.steer), -1.0, 1.0),
        handbrake: input.handbrake,
        low_range: input.low_range,
    }
}
