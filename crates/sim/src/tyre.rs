//! Grip between one tyre and the ground.

use crate::math::clamp;
use crate::tuning::TUNING;
use world::SurfaceProperties;

const NOMINAL_LOAD: f64 = (TUNING.mass * 9.81) / 4.0;
/// Beyond this multiple of peak slip the patch is fully sliding and stores no more deflection.
const MAX_SLIP: f64 = 4.0;

/// Share of peak friction at a normalised slip, where 1 is the peak. Below the peak this is the
/// brush model, with part of the patch still gripping. Above it, grip decays to the sliding value.
#[inline]
pub fn friction_curve(slip: f64, slide_grip: f64) -> f64 {
    if slip < 1.0 {
        return slip * (3.0 - 3.0 * slip + slip * slip);
    }
    let past = (slip - 1.0) / 0.9;
    slide_grip + (1.0 - slide_grip) / (1.0 + past * past)
}

/// Deflection of the contact patch plus the forces it produces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TyrePatch {
    /// Carcass deflection in metres, along and across the wheel.
    pub ux: f64,
    pub uy: f64,
    pub fx: f64,
    pub fy: f64,
    /// Normalised combined slip, where 1 is peak grip.
    pub slip: f64,
    /// dFx/d(slip speed), for the implicit wheel update.
    pub stiffness: f64,
}

/// Advances the patch by `h` seconds. Deflection follows slip speed over a relaxation length, so the
/// same equations give a steady slip curve at speed and a spring that holds the truck when parked.
///
/// * `slip_x`: wheel surface speed minus ground speed along the wheel
/// * `slip_y`: minus the ground speed across the wheel
/// * `roll`: absolute forward speed of the hub
#[inline]
pub fn step_tyre(patch: &mut TyrePatch, surface: &SurfaceProperties, load: f64, slip_x: f64, slip_y: f64, roll: f64, h: f64) {
    if load <= 0.0 {
        *patch = TyrePatch::default();
        return;
    }
    let t = &TUNING.tyre;
    let mut ux = (patch.ux + h * slip_x) / (1.0 + (h * roll) / t.relax_x);
    let mut uy = (patch.uy + h * slip_y) / (1.0 + (h * roll) / t.relax_y);
    let kx = 1.0 / (t.relax_x * surface.peak_slip);
    let ky = 1.0 / (t.relax_y * surface.peak_angle);
    let mut slip = ((ux * kx) * (ux * kx) + (uy * ky) * (uy * ky)).sqrt();
    if slip > MAX_SLIP {
        ux *= MAX_SLIP / slip;
        uy *= MAX_SLIP / slip;
        slip = MAX_SLIP;
    }
    let sensitivity = clamp(1.0 - t.load_sensitivity * (load / NOMINAL_LOAD - 1.0), 0.7, 1.12);
    let limit = surface.grip * sensitivity * load;
    let share = if slip > 1e-6 { (limit * friction_curve(slip, surface.slide_grip)) / slip } else { 3.0 * limit };
    // Damping matters only at a crawl, while the patch is still gripping.
    let grip = (1.0 - slip).max(0.0);
    let damping = (t.patch_damping * grip) / (1.0 + roll * 1.5);
    let mut fx = share * ux * kx + damping * slip_x;
    let mut fy = share * uy * ky + damping * slip_y;
    let total = (fx * fx + fy * fy).sqrt();
    if total > limit {
        fx *= limit / total;
        fy *= limit / total;
    }
    *patch = TyrePatch { ux, uy, fx, fy, slip, stiffness: damping + if slip < 1.0 { 3.0 * limit * kx * grip * h } else { 0.0 } };
}
