//! Deterministic hashing and value noise. The same input gives the same bits as the original in JavaScript.

/// The parts of `hash2` that depend on one axis only. Hashing many places in a row is quicker with them at hand.
#[inline(always)]
pub(crate) const fn hash_x(ix: i32) -> u32 {
    (ix as u32).wrapping_mul(0x27d4_eb2d)
}
#[inline(always)]
pub(crate) const fn hash_z(iz: i32) -> u32 {
    (iz as u32).wrapping_mul(0x1656_67b1)
}
#[inline(always)]
pub(crate) const fn hash_seed(seed: i32) -> u32 {
    (seed as u32).wrapping_mul(0x9e37_79b1)
}
#[inline(always)]
pub(crate) const fn hash_end(mixed: u32) -> u32 {
    let mut h = mixed;
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Integer hash to [0, 1). It uses only 32-bit integer maths, so it is bit-identical everywhere.
#[inline]
pub fn hash2(ix: i32, iz: i32, seed: i32) -> f64 {
    f64::from(hash_end(hash_x(ix) ^ hash_z(iz) ^ hash_seed(seed))) * (1.0 / 4_294_967_296.0)
}

#[inline]
pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Smooth value noise in [0, 1).
#[inline]
pub fn value_noise(x: f64, z: f64, seed: i32) -> f64 {
    let (ix, iz) = (x.floor(), z.floor());
    let (fx, fz) = (x - ix, z - iz);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let (ix, iz) = (ix as i32, iz as i32);
    let s = hash_seed(seed);
    let (x0, x1) = (hash_x(ix), hash_x(ix.wrapping_add(1)));
    let (z0, z1) = (hash_z(iz) ^ s, hash_z(iz.wrapping_add(1)) ^ s);
    let h = [x0 ^ z0, x1 ^ z0, x0 ^ z1, x1 ^ z1].map(|m| f64::from(hash_end(m)) * (1.0 / 4_294_967_296.0));
    lerp(lerp(h[0], h[1], ux), lerp(h[2], h[3], ux), uz)
}

/// `Math.round`: halves go up, also below zero.
#[inline]
pub fn js_round(x: f64) -> f64 {
    let up = x.ceil();
    if up - 0.5 > x { up - 1.0 } else { up }
}

/// `Math.sign`: 0 for 0, unlike `f64::signum`.
#[inline]
pub fn js_sign(x: f64) -> f64 {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
}

/// The original rounds a turn like this where it faces plants and buildings, and their places depend on it.
#[allow(clippy::approx_constant)]
pub(crate) const NEARLY_A_TURN: f64 = 6.283;
