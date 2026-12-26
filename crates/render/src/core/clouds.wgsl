// Clouds, marched through in a strip of the sky at a time and kept in a map of the whole sky.
struct Setup { density: f32, drift: vec2f, seed: f32 }
@group(1) @binding(0) var billows: texture_3d<f32>;
@group(1) @binding(1) var<uniform> setup: Setup;

const GROUND = 6371000.;
const LOW = 1500.;
const HIGH = 3900.;

@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
}
fn shell(up: f32, height: f32) -> f32 {
    let r = GROUND + height;
    return -GROUND * up + sqrt(GROUND * GROUND * (up * up - 1.) + r * r);
}
fn density(p: vec3f, fine: bool) -> f32 {
    let height = saturate1((length(p + vec3f(0., GROUND, 0.)) - GROUND - LOW) / (HIGH - LOW));
    let at = p + vec3f(setup.drift.x, 0., setup.drift.y) * 5000.;
    // Weather comes in patches of some kilometres.
    let patchy = textureSampleLevel(noise_map, smooth_repeat, at.xz / 42000. + setup.seed, 0.).x;
    let cover = saturate1(f.top.w * 1.18 - 0.1 + (patchy - 0.5) * 1.3 * (1. - f.top.w * 0.72));
    if cover <= 0.01 { return 0.; }
    let shape = textureSampleLevel(billows, smooth_repeat, at / vec3f(7200., 5200., 7200.), 0.).x;
    // Flat below, rounded above. A closed cover is a thinner, even sheet.
    let tall = mix(0.55, 0.95, saturate1(patchy * 1.4 - 0.2));
    let profile = smoothstep(0., 0.09, height) * smoothstep(tall, tall * 0.35, height);
    var d = saturate1((shape * profile - (1. - cover)) / max(cover, 0.05));
    if d <= 0. || !fine { return d; }
    let curl = textureSampleLevel(billows, smooth_repeat, at / 1500., 0.).y;
    d = saturate1((d - curl * 0.34 * (1. - d)) / (1. - curl * 0.34));
    return d;
}
fn lobe(c: f32, g: f32) -> f32 { return (1. - g * g) / pow(1. + g * g - 2. * g * c, 1.5); }

@fragment
fn march(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let uv = pixel.xy / vec2f(1536., 448.);
    let up = square(1. - uv.y);
    let turn = (uv.x - 0.5) * 2. * PI;
    let flat_ = sqrt(max(1. - up * up, 0.));
    let ray = vec3f(sin(turn) * flat_, up, -cos(turn) * flat_);
    let from_ = shell(up, LOW);
    let to = min(shell(up, HIGH), from_ + 26000.);
    let steps = 56.;
    let stride = (to - from_) / steps;
    var t = from_ + stride * (0.3 + 0.4 * dither(pixel.xy));
    let c = dot(ray, f.caster.xyz);
    let phase = mix(lobe(c, 0.72), lobe(c, -0.18), 0.55) * 0.62 + 0.38;
    var light = vec3f(0.);
    var clear = 1.;
    var where_ = 0.;
    var weight = 0.;
    for (var i = 0.; i < steps && clear > 0.012; i += 1.) {
        let p = ray * t;
        let d = density(p, true);
        if d > 0.004 {
            var shade = 0.;
            var reach = 90.;
            for (var k = 0; k < 5; k++) {
                shade += density(p + f.caster.xyz * reach, k < 2) * reach;
                reach *= 1.75;
            }
            let thick = d * setup.density;
            // Two terms stand for light that is scattered many times inside.
            let beam = max(exp(-shade * setup.density * 0.9), exp(-shade * setup.density * 0.22) * 0.32);
            let powder = 1. - exp(-d * 5.) * 0.55;
            let height = saturate1((p.y - LOW) / (HIGH - LOW));
            let around = mix(f.edge.rgb * 0.55 + f.below.rgb * 0.25, f.top.rgb * 0.7 + f.edge.rgb * 0.62, height);
            let here = f.sunlight.rgb * PI * 0.62 * phase * beam * powder + around * (0.5 + 0.5 * exp(-d * 1.5));
            let pass_ = exp(-thick * stride);
            light += here * (1. - pass_) * clear;
            where_ += t * (1. - pass_) * clear;
            weight += (1. - pass_) * clear;
            clear *= pass_;
        }
        t += stride;
    }
    // Far clouds sink into the air.
    let far = where_ / max(weight, 1e-4);
    let seen = exp(-far * (0.000016 + f.air.x * 0.055 + f.air.y * 0.2));
    let air = air_colour(ray);
    light = mix(air * weight, light, seen);
    let low = smoothstep(0., 0.035, up);
    return vec4f(light * low, 1. - (1. - clear) * low);
}
