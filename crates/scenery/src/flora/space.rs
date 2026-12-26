//! Three numbers that stand for a place or a direction, for makers of shapes.
pub type V3 = [f32; 3];

pub fn add(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
pub fn sub(a: V3, b: V3) -> V3 {
    add(a, b, -1.)
}
pub fn mix(a: V3, b: V3, t: f32) -> V3 {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
/// The same direction one long. A direction without length points up.
pub fn unit(a: V3) -> V3 {
    let l = length(a);
    if l > 1e-9 { a.map(|v| v / l) } else { [0., 1., 0.] }
}
/// Turns a direction around an axis one long.
pub fn turn(v: V3, axis: V3, angle: f32) -> V3 {
    let (s, c) = angle.sin_cos();
    let side = cross(axis, v);
    let along = dot(axis, v) * (1. - c);
    std::array::from_fn(|k| v[k] * c + side[k] * s + axis[k] * along)
}
