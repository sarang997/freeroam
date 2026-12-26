//! Small helpers. Angles in radians, quaternions as (x, y, z, w).

use world::{Quat, Vec3};

/// `Math.min(hi, Math.max(lo, v))`: when the limits cross, the upper one wins.
#[inline]
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(v).min(hi)
}

/// Like `Math.sign`: zero for zero, unlike `f64::signum`.
#[inline]
pub fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Length of a vector.
#[inline]
pub fn length(x: f64, y: f64, z: f64) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// Moves `value` toward `target` by at most `max_delta`.
#[inline]
pub fn approach(value: f64, target: f64, max_delta: f64) -> f64 {
    if value < target {
        target.min(value + max_delta)
    } else {
        target.max(value - max_delta)
    }
}

#[inline]
pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let tx = 2.0 * (q.y * v.z - q.z * v.y);
    let ty = 2.0 * (q.z * v.x - q.x * v.z);
    let tz = 2.0 * (q.x * v.y - q.y * v.x);
    Vec3 {
        x: v.x + q.w * tx + q.y * tz - q.z * ty,
        y: v.y + q.w * ty + q.z * tx - q.x * tz,
        z: v.z + q.w * tz + q.x * ty - q.y * tx,
    }
}

pub fn yaw_quat(yaw: f64) -> Quat {
    Quat { x: 0.0, y: (yaw / 2.0).sin(), z: 0.0, w: (yaw / 2.0).cos() }
}

/// Heading of the truck's forward axis: 0 faces +Z, positive turns toward +X.
pub fn yaw_of(q: Quat) -> f64 {
    let f = rotate(q, Vec3 { x: 0.0, y: 0.0, z: 1.0 });
    f.x.atan2(f.z)
}

pub fn multiply_quat(a: Quat, b: Quat) -> Quat {
    Quat {
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    }
}

#[inline]
pub(crate) fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

#[inline]
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x }
}

/// `a + b * k`
#[inline]
pub(crate) fn plus(a: Vec3, b: Vec3, k: f64) -> Vec3 {
    Vec3 { x: a.x + b.x * k, y: a.y + b.y * k, z: a.z + b.z * k }
}

#[inline]
pub(crate) fn minus(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }
}

#[inline]
pub(crate) fn times(a: Vec3, k: f64) -> Vec3 {
    Vec3 { x: a.x * k, y: a.y * k, z: a.z * k }
}
