// For layers that draw an InstanceField. Bound as group 2.
struct Instance { at: vec3f, what: u32, scale: f32, a: u32, b: u32, c: u32 }
@group(2) @binding(0) var<storage, read> field: array<Instance>;
@group(2) @binding(1) var<storage, read> chosen: array<vec2u>;
@group(2) @binding(2) var<storage, read> corners: array<vec4f>;
struct Drawn { it: Instance, rel: vec3f, fade: f32 }
/// `fade` runs from 0 to 1 for a level that takes over, and from −1 to 0 for one that gives way. Together they
/// cover every pixel once.
fn drawn(i: u32) -> Drawn {
    let c = chosen[i];
    let it = field[c.x];
    return Drawn(it, it.at + corners[it.what >> 12u].xyz, bitcast<f32>(c.y));
}
/// Whether this pixel belongs to the other level of detail.
fn faded(fade: f32, pixel: vec2f) -> bool {
    let d = dither(pixel);
    return select(d < 1. + fade, d >= fade, fade >= 0.) && fade != 1.;
}
