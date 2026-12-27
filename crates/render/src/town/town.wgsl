// Everything built, close by. Bound as group 1.
@group(1) @binding(0) var skins: texture_2d_array<f32>;
@group(1) @binding(1) var leans: texture_2d_array<f32>;
@group(1) @binding(2) var lights: texture_2d_array<f32>;
@group(1) @binding(3) var sharp: sampler;

struct Wall {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    /// Paint, and how much of the sky is seen.
    @location(3) tint: vec4f,
    /// Metres above the ground floor of its building.
    @location(4) up: f32,
    @location(5) @interpolate(flat) material: u32,
    /// Fade, luck of the window, seed of the building.
    @location(6) @interpolate(flat) look: vec3f,
}

/// Whether the lamps of a building are lit, from its seed: places with opening hours have them in the whole part, in
/// quarters of an hour, and put their lamps out when they close.
fn attended(seed: f32) -> f32 {
    if seed < 1. { return 1.; }
    let closes = floor(seed / 128.) * 0.25;
    let opens = (floor(seed) % 128.) * 0.25;
    let hour = f.more.z;
    return select(0., 1., (hour >= opens && hour < closes) || hour + 24. < closes);
}

fn linear_of(c: vec3f) -> vec3f { return pow(c, vec3f(2.2)); }

/// A room behind a window, as somebody outside sees it: a floor, walls and a lamp, without any of them being there.
/// `at` is the place on the pane in metres from its middle, `ray` where the eye looks, both along the wall, up and inward.
fn room(at: vec2f, ray: vec3f, luck: f32) -> vec3f {
    let half_ = vec2f(1.35, 1.25);
    let deep = 2.6 + luck * 1.2;
    let slope = ray / max(ray.z, 0.05);
    // How far in the ray meets a side, the floor or ceiling, or the wall at the back.
    let side = select(half_.x + at.x, half_.x - at.x, slope.x > 0.) / max(abs(slope.x), 1e-3);
    let level = select(half_.y + at.y, half_.y - at.y, slope.y > 0.) / max(abs(slope.y), 1e-3);
    let t = min(min(side, level), deep);
    let p = vec3f(at + slope.xy * t, t);
    var tone = mix(vec3f(0.55, 0.47, 0.36), vec3f(0.36, 0.45, 0.42), step(0.5, fract(luck * 17.)));
    if level < side && level < deep { tone = select(vec3f(0.24, 0.16, 0.10), vec3f(0.62, 0.58, 0.5), slope.y > 0.); }
    // A cupboard or a picture on the wall at the back.
    let q = abs(p.xy - vec2f((fract(luck * 7.) - 0.5) * 1.6, -0.35)) - vec2f(0.45, 0.85);
    if t >= deep && max(q.x, q.y) < 0.02 { tone *= 0.45; }
    let lamp = vec3f((fract(luck * 29.) - 0.5) * 0.8, 1.05, deep * 0.55) - p;
    return tone * (0.22 + 1.5 / (1. + dot(lamp, lamp) * 1.4));
}

fn paint_wall(v: Wall, cut: bool, whole: bool) -> vec4f {
    let skin = v.material & 0xffu;
    let glow = (v.material >> 25u) & 3u;
    let gloss = f32((v.material >> 16u) & 255u) / 255.;
    let texel = textureSample(skins, sharp, v.uv, skin);
    if cut && texel.a < 0.45 { discard; }
    let light = textureSample(lights, sharp, v.uv, skin).rg;
    let relief = (textureSample(leans, sharp, v.uv, skin).rg - 0.50196) * 2.;
    let far = length(v.rel);
    let glass = select(smoothstep(0.36, 0.12, texel.a), 0., cut);
    let tint = linear_of(v.tint.rgb);
    var colour = texel.rgb * select(mix(vec3f(1.), tint, smoothstep(0.72, 0.95, texel.a)), tint, cut);

    // Rust breaks out in some places only, and joints are full of dust.
    let base = luminance(texel.rgb);
    let place_ = wrapped(v.rel);
    if skin == 4u {
        let rusty = smoothstep(0.52, 0.72, noise(place_.xz / 13. + v.look.z).x) * (1. - smoothstep(0.72, 0.95, texel.a));
        colour = mix(tint * 0.62 * (0.75 + base), vec3f(0.19, 0.105, 0.062) * (0.7 + base * 1.2), rusty * 0.8);
        colour = mix(colour, texel.rgb * tint, smoothstep(0.72, 0.95, texel.a));
    }
    if skin == 2u || skin == 25u { colour = mix(colour, vec3f(0.17, 0.155, 0.135) * tint, smoothstep(0.075, 0.012, base) * 0.85); }
    // Cedar turns grey in sun and rain.
    if skin == 6u || skin == 9u || skin == 11u || skin == 12u { colour = mix(vec3f(luminance(colour)) * vec3f(1.06, 1., 0.93), colour, 0.62) * 0.88; }

    // Axes of the picture on the surface, for its relief.
    let dx = dpdx(v.rel);
    let dy = dpdy(v.rel);
    let du = dpdx(v.uv);
    let dv = dpdy(v.uv);
    let n = normalize(v.normal);
    let across = cross(dy, n) * du.x + cross(n, dx) * dv.x;
    let along = cross(dy, n) * du.y + cross(n, dx) * dv.y;
    let size = inverseSqrt(max(max(dot(across, across), dot(along, along)), 1e-20));

    let w = wrapped(v.rel);
    let upright = 1. - smoothstep(0.35, 0.7, abs(n.y));
    let lie = select(w.x, w.z, abs(n.x) > abs(n.z));
    let stain = noise(vec2f(lie, w.y) / vec2f(11., 17.)).xyz;
    // Streaks where rain runs down, damp near the ground, dust on what is level.
    let streak = noise(vec2f(lie / 2.1, w.y / 46. + v.look.z)).y;
    let porous = 1. - gloss;
    var age = mix(1., 0.80 + 0.36 * stain.x, porous);
    age *= mix(1., mix(1., 0.66, smoothstep(0.5, 0.78, streak)), upright * porous * 0.8);
    let damp = (1. - smoothstep(-0.1, 0.9 + stain.y * 0.9, v.up)) * upright;
    colour *= age * mix(vec3f(1.), vec3f(0.60, 0.56, 0.48), damp * 0.8 * porous);
    // Moss sits on slates and on the shaded side of old walls, where rain comes often.
    let green = smoothstep(0.55, 0.78, stain.z + 0.12 * stain.y) * (1. - smoothstep(-0.2, 0.25, n.z * 1.)) * f.air.w;
    let old = select(0., 1., skin == 5u || skin == 25u || skin == 2u || skin == 23u);
    colour = mix(colour, vec3f(0.075, 0.095, 0.036) * (0.6 + texel.g), green * old * select(0.35, 0.7, n.y > 0.4));

    var s = surface(v.rel, n, colour, mix(0.93, 0.36, gloss));
    s.rough = clamp(light.x * mix(1.08, 0.62, gloss), 0.08, 1.);
    s.normal = normalize(n - (across * relief.x + along * relief.y) * size * (1. - glass) * 0.9);
    s.open = v.tint.a * light.y;
    if (v.material & (1u << 27u)) != 0u { s.metal = 0.8; }
    if skin == 4u { s.metal = 0.30 * smoothstep(0.72, 0.95, texel.a); }
    // Walls face away from their own windows, and roofs lie above them.
    s.homely = 0.42 * (1. - 0.7 * smoothstep(0.3, 0.8, n.y));

    let evening = f.sun.w * attended(v.look.z);
    if glass > 0.01 {
        s.rough = mix(s.rough, 0.07, glass);
        s.normal = normalize(mix(s.normal, n + (stain - 0.5) * 0.025, glass));
        let someone = step(v.look.y, 0.44) * step(0.02, v.look.y);
        // Curtains and frames of the picture stay in front of the room.
        let drawn_ = smoothstep(0.03, 0.10, luminance(texel.rgb));
        var inside = vec3f(0.55, 0.46, 0.34) * 0.8;
        if whole && far < 70. && upright > 0.5 {
            let right = normalize(vec3f(n.z, 0., -n.x));
            let ray = v.rel / far;
            // The picture is 3 m wide and a storey high, and rooms are as wide.
            let q = fract(v.uv);
            inside = room(vec2f((q.x - 0.5) * 2.4, (0.55 - q.y) * 2.6), vec3f(dot(ray, right), ray.y, -dot(ray, n)), fract(v.look.y * 91.7));
        }
        let hue = window_light(v.look.y);
        let strength = 0.5 + 0.9 * fract(v.look.y * 13.1);
        s.glow += hue * mix(inside * 1.7, vec3f(0.42) + texel.rgb * 2., drawn_ * 0.7) * glass * someone * strength * evening;
        // By day a little of the room is seen past the reflection.
        s.albedo = mix(s.albedo, inside * 0.10, glass * 0.6 * (1. - drawn_) * (1. - evening));
    }
    if glow == 3u {
        s.glow += s.albedo * vec3f(1., 0.74, 0.42) * select(2.1, 1.05, v.look.z >= 1.) * evening;
        s.open *= 0.75;
    } else if glow != 0u {
        let lit_ = max(evening, step(1.5, f32(glow)) * attended(v.look.z));
        s.glow += texel.rgb * tint * vec3f(1., 0.86, 0.62) * select(1.05, 3.2, skin == 27u) * lit_;
    }

    if f.ground.x > 0. { s = soaked(s, f.ground.x * mix(0.55, 1., smoothstep(-0.2, 0.5, n.y)), porous * 0.85 * (1. - glass)); }
    // Snow lies on whatever is level, a little ragged at its edges, and clings to sills and rails.
    let fresh = snowed(v.rel, normalize(n + vec3f(0., (stain.y - 0.5) * 0.35, 0.)));
    s.albedo = mix(s.albedo, vec3f(0.82, 0.86, 0.92), fresh);
    s.rough = mix(s.rough, 0.9, fresh);
    s.metal *= 1. - fresh;
    s.normal = normalize(mix(s.normal, n, fresh * 0.8));
    s.glow *= 1. - fresh;
    return finish(lit(s), v.rel);
}
