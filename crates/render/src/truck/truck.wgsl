struct Truck { parts: array<mat4x4f, 17>, paint: vec4f, lamps: vec4f, amber: vec4f, dents: array<vec4f, 2> }
@group(1) @binding(0) var<uniform> truck: Truck;
@group(1) @binding(1) var occlusion: texture_2d_array<f32>;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tint: vec4f,
    @location(4) own: vec3f,
    @location(5) finish: vec2f,
    @location(6) @interpolate(flat) kind: u32,
    @location(7) @interpolate(flat) part: u32,
    @location(8) up: f32,
}
@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Out {
    let m = truck.parts[i];
    var q = p;
    if i < 2u { q = bent(p, truck.dents); }
    let rel = (m * vec4f(q, 1.)).xyz;
    // Springs are squeezed along Y, so normals need the opposite.
    let k = vec3f(dot(m[0].xyz, m[0].xyz), dot(m[1].xyz, m[1].xyz), dot(m[2].xyz, m[2].xyz));
    // The fourth byte holds what rounding took from the other three.
    let extra = u32(i32(round(n.w * 127.)) & 255);
    var fine = n.xyz + (vec3f(f32(extra & 7u) - 3.5, f32((extra >> 3u) & 7u) - 3.5, (f32(extra >> 6u) - 1.5) * 2.) / 8.) / 127.;
    if i < 2u && truck.dents[0].w != 0. { fine = bent_normal(p, fine, q, truck.dents); }
    let normal = normalize((m * vec4f(fine / k, 0.)).xyz);
    let b = vec4u(material & 255u, (material >> 8u) & 255u, (material >> 16u) & 255u, material >> 24u);
    let kind = b.z;
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normal, uv, tint, p, vec2f(f32(b.x) / 255., select(f32(b.y) / 255., f32(b.y), kind == 2u)), kind, i, n.y);
}

@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let body = v.part == 0u;
    let shade = select(v.tint.a, textureSample(occlusion, smooth_clamp, v.uv, 0).r, body);
    let base = pow(v.tint.rgb, vec3f(2.2));
    let patches = noise(v.own.xz * 0.35 + v.own.y * 0.21).x;
    let soil = vec3f(0.235, 0.195, 0.145);
    var film: f32;
    if body {
        // Dust gathers low down and in sheltered corners.
        let low = 1. - smoothstep(-0.1, 1.15, v.own.y);
        film = clamp((low * low * 0.85 + (1. - shade) * 0.35 + 0.05) * (patches * 0.7 + 0.55) * truck.paint.w, 0., 0.9);
    } else {
        film = clamp(truck.paint.w * 0.42 * (patches * 0.5 + 0.75), 0., 0.8);
    }
    let lamp = v.kind == 2u;
    if lamp { film = 0.; }
    let clean = select(base, truck.paint.rgb, v.kind == 1u);
    var s = surface(v.rel, normalize(v.normal), mix(clean, soil, film), mix(v.finish.x, 0.95, film));
    s.metal = select(v.finish.y * (1. - film), 0., lamp);
    s.open = shade;
    if lamp {
        let which = u32(v.finish.y) & 3u;
        var power = truck.lamps[which];
        // The modelled lamps on the roof share the number of the headlamps, and the indicators that of each other.
        if which == 0u && v.own.y > 1.1 { power = truck.lamps.w; }
        if which == 3u { power = select(truck.amber.y, truck.amber.x, v.own.x > 0.); }
        s.glow = base * power;
    }
    if body && truck.dents[0].w != 0. { s = scrape(s, v.own, truck.dents[0], false); }
    if body && truck.dents[1].w != 0. { s = scrape(s, v.own, truck.dents[1], false); }
    if f.ground.x > 0. { s = soaked(s, f.ground.x, film); }
    var colour = lit(s);
    if v.kind == 1u {
        // Clear lacquer over the paint.
        let eye = -normalize(v.rel);
        let nv = saturate1(dot(s.normal, eye));
        let gloss = (0.04 + 0.96 * pow(1. - nv, 5.)) * (1. - film) * shade;
        colour = colour * (1. - gloss) + mirrored(reflect(-eye, s.normal), 0.04) * gloss * hills(v.rel).y;
    }
    return finish(colour, v.rel);
}
@fragment fn glass_fragment(v: Out) -> @location(0) vec4f {
    let n = normalize(v.normal);
    let eye = -normalize(v.rel);
    let nv = saturate1(abs(dot(n, eye)));
    let gloss = 0.05 + 0.95 * pow(1. - nv, 5.);
    let sky = mirrored(reflect(-eye, n), 0.03) * hills(v.rel).y;
    let dust = truck.paint.w * 0.06;
    var splinter = 0.;
    if truck.dents[0].w != 0. {
        splinter = max(cracks(v.own - truck.dents[0].xyz, truck.dents[0]), cracks(v.own - truck.dents[1].xyz, truck.dents[1]));
    }
    let alpha = saturate1(0.46 + gloss * 0.6 + dust * 0.5 + splinter);
    let colour = vec3f(0.008, 0.010, 0.011) + vec3f(0.38, 0.45, 0.49) * splinter + sky * gloss + vec3f(0.2, 0.17, 0.13) * dust * f.above.rgb;
    return vec4f(exposed(aerial(colour / alpha, v.rel)), alpha);
}
