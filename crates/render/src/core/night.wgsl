// The night sky, shared by what paints it and by the stars.
struct Heaven { axes: array<vec4f, 3>, galaxy: array<vec4f, 3>, moon: vec4f }
@group(1) @binding(0) var<uniform> night: Heaven;
@group(1) @binding(1) var milky_map: texture_2d<f32>;
@group(1) @binding(2) var moon_map: texture_2d<f32>;

/// Sine of half the width of the moon, which is twice as wide as the real one.
const MOON = 0.0092;

/// What haze and fog leave of something in the sky.
fn sky_clear(ray: vec3f) -> f32 {
    let clear = clearness(ray * 24000.);
    let thick = saturate1((f.air.y - 0.00005) * 900. + f.deck.z * 20.);
    return mix(1., clear, thick) * smoothstep(-0.01, 0.11, ray.y);
}
