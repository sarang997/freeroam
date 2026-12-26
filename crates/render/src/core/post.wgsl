// From light to a picture: bloom, film curve, grading.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smooth_clamp: sampler;
@group(0) @binding(2) var bloom: texture_2d<f32>;
@group(0) @binding(3) var<uniform> p: Post;
struct Post { bloom: f32, sharpen: f32, vignette: f32, time: f32, night: f32, encode: f32, size: vec2f, balance: vec3f, contrast: f32, saturation: f32 }
struct Corner { @builtin(position) clip: vec4f, @location(0) uv: vec2f }
@vertex
fn corner(@builtin(vertex_index) i: u32) -> Corner {
    let q = vec2f(f32(i & 1u) * 2., f32(i >> 1u) * 2.);
    return Corner(vec4f(q * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.), q);
}
fn tap(uv: vec2f) -> vec3f { return textureSampleLevel(source, smooth_clamp, uv, 0.).rgb; }
fn calm(c: vec3f) -> vec4f { return vec4f(c, 1.) / (1. + max(c.r, max(c.g, c.b))); }

/// The first step down also keeps single bright pixels from flickering.
@fragment
fn first(in: Corner) -> @location(0) vec4f {
    let t = 1. / vec2f(textureDimensions(source));
    var s = vec4f(0.);
    s += calm(tap(in.uv + t * vec2f(-1., -1.)));
    s += calm(tap(in.uv + t * vec2f(1., -1.)));
    s += calm(tap(in.uv + t * vec2f(-1., 1.)));
    s += calm(tap(in.uv + t * vec2f(1., 1.)));
    return vec4f(s.rgb / s.a, 1.);
}
@fragment
fn down(in: Corner) -> @location(0) vec4f {
    let t = 1. / vec2f(textureDimensions(source));
    var s = tap(in.uv) * 0.125;
    for (var k = 0u; k < 4u; k++) {
        let d = vec2f(f32(k & 1u), f32(k >> 1u)) * 2. - 1.;
        s += tap(in.uv + d * t) * 0.125 + tap(in.uv + d * t * 2.) * 0.03125;
    }
    s += (tap(in.uv + vec2f(2., 0.) * t) + tap(in.uv - vec2f(2., 0.) * t) + tap(in.uv + vec2f(0., 2.) * t) + tap(in.uv - vec2f(0., 2.) * t)) * 0.0625;
    return vec4f(s, 1.);
}
@fragment
fn up(in: Corner) -> @location(0) vec4f {
    let t = 1. / vec2f(textureDimensions(source));
    var s = tap(in.uv) * 0.25;
    s += (tap(in.uv + vec2f(t.x, 0.)) + tap(in.uv - vec2f(t.x, 0.)) + tap(in.uv + vec2f(0., t.y)) + tap(in.uv - vec2f(0., t.y))) * 0.125;
    s += (tap(in.uv + t) + tap(in.uv - t) + tap(in.uv + vec2f(t.x, -t.y)) + tap(in.uv + vec2f(-t.x, t.y))) * 0.0625;
    return vec4f(s, 1.);
}

// A film curve that lets bright colours fade to white instead of turning into a pure hue (AgX, after Troy Sobotka).
fn curve(x: vec3f) -> vec3f {
    let a = x * x;
    let b = a * a;
    return 15.5 * b * a - 40.14 * b * x + 31.96 * b - 6.868 * a * x + 0.4298 * a + 0.1191 * x - 0.00232;
}
fn film(light: vec3f) -> vec3f {
    let into = mat3x3f(vec3f(0.842479062253094, 0.0423282422610123, 0.0423756549057051), vec3f(0.0784335999999992, 0.878468636469772, 0.0784336), vec3f(0.0792237451477643, 0.0791661274605434, 0.879142973793104));
    let out = mat3x3f(vec3f(1.19687900512017, -0.0528968517574562, -0.0529716355144438), vec3f(-0.0980208811401368, 1.15190312990417, -0.0980434501171241), vec3f(-0.0990297440797205, -0.0989611768448433, 1.15107367264116));
    // Contrast turns around middle grey, before the curve, so that neither end is cut off.
    let stops = (log2(max(into * light, vec3f(1e-10))) + 12.47393) / 16.5;
    let v = clamp((stops - 0.606) * p.contrast + 0.606, vec3f(0.), vec3f(1.));
    // Deeper than the plain curve, but less so in the shadows, which keep what is in them.
    var c = max(curve(v), vec3f(0.));
    c = pow(c, mix(vec3f(1.13), vec3f(1.27), smoothstep(vec3f(0.05), vec3f(0.5), c)));
    // Dull colours gain more than strong ones, which would lose their detail.
    let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let top = max(c.r, max(c.g, c.b));
    let strong = (top - min(c.r, min(c.g, c.b))) / max(top, 1e-3);
    c = max(mix(vec3f(grey), c, mix(1.55, 1.26, strong) * p.saturation), vec3f(0.));
    return pow(max(out * c, vec3f(0.)), vec3f(2.2));
}
fn grain(q: vec2f) -> f32 {
    let r = fract(vec3f(q.xyx) * 0.1031 + p.time);
    let s = r + dot(r, r.yzx + 33.33);
    return fract((s.x + s.y) * s.z);
}
@fragment
fn develop(in: Corner) -> @location(0) vec4f {
    var c = tap(in.uv);
    if p.sharpen > 0. {
        let t = 1. / vec2f(textureDimensions(source));
        let n = array<vec3f, 4>(tap(in.uv + vec2f(t.x, 0.)), tap(in.uv - vec2f(t.x, 0.)), tap(in.uv + vec2f(0., t.y)), tap(in.uv - vec2f(0., t.y)));
        let lo = min(c, min(min(n[0], n[1]), min(n[2], n[3])));
        let hi = max(c, max(max(n[0], n[1]), max(n[2], n[3])));
        // Never past what the neighbours show, so that edges do not ring.
        c = clamp(c + (c - (n[0] + n[1] + n[2] + n[3]) * 0.25) * p.sharpen, lo, hi);
    }
    let wide = textureSampleLevel(bloom, smooth_clamp, in.uv, 0.).rgb;
    c = mix(c, wide, p.bloom);
    // Eyes get used to each part of a view a little: dark parts open up, and bright ones keep their detail.
    let local = dot(wide, vec3f(0.2126, 0.7152, 0.0722));
    c *= p.balance * mix(clamp(pow(max(local, 1e-3) / 0.24, -0.11), 0.88, 1.25), 1., p.night * 0.6);
    let q = (in.uv - 0.5) * vec2f(1., p.size.y / p.size.x) * 1.15;
    c *= 1. - p.vignette * smoothstep(0.08, 0.75, dot(q, q) * 2.);
    // Eyes see less colour in the dark.
    let grey = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    c = mix(c, vec3f(0.66, 0.9, 1.42) * grey, p.night * 0.6 * smoothstep(0.3, 0.02, grey));
    c = film(c);
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3f(0.)), vec3f(1. / 2.4)) - 0.055;
    let coded = select(high, low, c <= vec3f(0.0031308));
    let shown = select(c, coded, p.encode > 0.5);
    return vec4f(shown + (grain(in.clip.xy) - 0.5) / 255., 1.);
}
