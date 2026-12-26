//! The state of a truck as plain numbers, and what a renderer reads from it.

use crate::tuning::{STATIC_LENGTH, TUNING, WHEEL_POSITIONS};
use world::{Quat, Vec3};

/// Layout of the internal state after the 13 rigid-body floats: position, rotation, velocity, spin.
pub mod x {
    pub const STEER: usize = 13;
    pub const THROTTLE: usize = 14;
    pub const BRAKE: usize = 15;
    pub const ENGINE: usize = 16;
    pub const GEAR: usize = 17;
    pub const DIRECTION: usize = 18;
    pub const SHIFT_TIMER: usize = 19;
    pub const SINCE_SHIFT: usize = 20;
    pub const DIRECTION_TIMER: usize = 21;
    pub const LOW_RANGE: usize = 22;
    pub const SAFE_X: usize = 23;
    pub const SAFE_Z: usize = 24;
    pub const SAFE_YAW: usize = 25;
    pub const PENDING_X: usize = 26;
    pub const PENDING_Z: usize = 27;
    pub const PENDING_YAW: usize = 28;
    pub const PENDING_TICKS: usize = 29;
    pub const RECOVERIES: usize = 30;
    pub const CHECKPOINT: usize = 31;
    pub const LAPS: usize = 32;
    /// Times the truck was put somewhere rather than driven there.
    pub const PLACEMENTS: usize = 33;
    pub const WHEELS: usize = 34;
}

/// Per wheel: strut length, strut speed, spin speed, patch deflection along and across, roll angle, depth dug into soft ground.
pub const WHEEL_STRIDE: usize = 7;
pub const TRUCK_STATE_SIZE: usize = x::WHEELS + WHEEL_STRIDE * 4;

/// Everything needed to rewind a truck and replay inputs, as 32-bit floats.
pub type TruckState = [f32; TRUCK_STATE_SIZE];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelPose {
    pub suspension_length: f64,
    pub steer: f64,
    /// Roll angle in radians.
    pub spin: f64,
}

/// What a renderer needs to draw a truck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckPose {
    pub position: Vec3,
    pub rotation: Quat,
    pub wheels: [WheelPose; 4],
    pub braking: bool,
    pub reversing: bool,
}

impl Default for TruckPose {
    fn default() -> Self {
        create_pose()
    }
}

pub fn create_pose() -> TruckPose {
    TruckPose {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        wheels: [WheelPose { suspension_length: STATIC_LENGTH, steer: 0.0, spin: 0.0 }; 4],
        braking: false,
        reversing: false,
    }
}

/// Ackermann geometry: the inner wheel turns further than the outer one.
pub fn wheel_steer(steer: f64, wheel: usize) -> f64 {
    if wheel > 1 || steer.abs() < 1e-4 {
        return 0.0;
    }
    (TUNING.wheelbase / (TUNING.wheelbase / steer.tan() - WHEEL_POSITIONS[wheel].x)).atan()
}

pub fn read_pose(s: &TruckState) -> TruckPose {
    let at = |i: usize| f64::from(s[i]);
    TruckPose {
        position: Vec3 { x: at(0), y: at(1), z: at(2) },
        rotation: Quat { x: at(3), y: at(4), z: at(5), w: at(6) },
        wheels: std::array::from_fn(|i| {
            let k = x::WHEELS + i * WHEEL_STRIDE;
            WheelPose { suspension_length: at(k), steer: wheel_steer(at(x::STEER), i), spin: at(k + 5) }
        }),
        braking: at(x::BRAKE) > 0.05,
        reversing: s[x::DIRECTION] == -1.0,
    }
}

/// Signed speed along the nose, in m/s.
pub fn state_speed(s: &TruckState) -> f64 {
    let [x, y, z, w] = [3, 4, 5, 6].map(|i| f64::from(s[i]));
    let [vx, vy, vz] = [7, 8, 9].map(|i| f64::from(s[i]));
    2.0 * (x * z + w * y) * vx + 2.0 * (y * z - w * x) * vy + (1.0 - 2.0 * (x * x + y * y)) * vz
}
