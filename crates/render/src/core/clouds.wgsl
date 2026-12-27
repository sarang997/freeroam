// Clouds, marched through in a strip of the sky at a time and kept in a map of the whole sky.
struct Setup { density: f32, drift: vec2f, seed: f32, presence: f32, wisps: f32 }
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
    let whole = (f.top.w * 1.18 - 0.1 + (patchy - 0.5) * 1.3 * (1. - f.top.w * 0.72));
    let cover = saturate1(whole) * setup.presence;
    if cover <= 0.01 { return 0.; }
    let shape = textureSampleLevel(billows, smooth_repeat, at / vec3f(7200., 5200., 7200.), 0.).x;
    // Flat below, rounded above. A closed cover is a thinner, even sheet.
    let tall = mix(0.55, 0.95, saturate1(patchy * 1.4 - 0.2));
    let profile = smoothstep(0., 0.09, height) * smoothstep(tall, tall * 0.35, height);
    var d = saturate1((shape * profile - (1. - cover)) / max(cover, 0.05));
    if d <= 0. || !fine { return d; }
    let curl = textureSampleLevel(billows, smooth_repeat, at / 1500., 0.).y;
    let edge = mix(0.34, 0.66, mountain_day());
    d = saturate1((d - curl * edge * (1. - d)) / (1. - curl * edge));
    return d;
}
/// Ice clouds nine kilometres up: thin threads that the wind has drawn out, in patches that leave most of the sky free.
fn wisps(ray: vec3f) -> vec4f {
    // Seen flat they would all shrink to stripes above the horizon, so their sheet bends down toward it.
    let t = 9000. / (ray.y + 0.3);
    let level = log2(max(t / 9000., 1.));
    let at = ray.xz * t + setup.drift * 4000.;
    let bend = textureSampleLevel(noise_map, smooth_repeat, at / 160000. + 0.13, level + 3.).xy - 0.5;
    let along = normalize(vec2f(0.83, 0.56) + bend * 0.45);
    let q = vec2f(dot(at, along), dot(at, vec2f(-along.y, along.x)));
    let patch_ = textureSampleLevel(noise_map, smooth_repeat, at / vec2f(105000., 82000.) + setup.seed, level).x;
    let body = smoothstep(0.7 - 0.17 * setup.wisps, 0.93 - 0.14 * setup.wisps, patch_ + bend.x * 0.25);
    if body <= 0. { return vec4f(0., 0., 0., 1.); }
    let wide = textureSampleLevel(noise_map, smooth_repeat, q / vec2f(120000., 24000.) + bend * 0.12, level + 1.5).y;
    let fine = textureSampleLevel(noise_map, smooth_repeat, q / vec2f(76000., 7000.) + bend.yx * 0.2, level + 1.).y;
    let thread = saturate1(wide * 0.85 + fine * 0.5 - 0.4);
    let d = body * thread * thread * 2.6 * setup.wisps * smoothstep(0.02, 0.16, ray.y);
    let c = dot(ray, f.caster.xyz);
    let light = f.sunlight.rgb * PI * (0.075 + 0.06 * lobe(c, 0.7)) + f.edge.rgb * 0.8;
    let cover = 1. - exp(-d * 1.5);
    return vec4f(min(light, vec3f(1.)) * cover, 1. - cover * 0.8);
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
    // Without heaps there is nothing to march through, and such a sky costs almost nothing.
    let steps = select(0., 56., setup.presence > 0.02);
    let stride = (to - from_) / 56.;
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
            let sunlit = mountain_day();
            let directed = f.sunlight.rgb * PI * (0.62 + 0.26 * sunlit) * phase * beam * powder;
            let ambient = around * (0.5 + 0.5 * exp(-d * 1.5));
            let here = directed + ambient * mix(vec3f(1.), vec3f(0.59, 0.69, 0.94), sunlit);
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
    if setup.wisps > 0.01 {
        let high = wisps(ray);
        light += high.rgb * clear;
        clear *= high.a;
    }
    return vec4f(light * low, 1. - (1. - clear) * low);
}
