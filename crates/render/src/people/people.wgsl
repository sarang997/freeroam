struct Person { place: vec4f, form: vec4f, parts: vec4u, dyes: array<vec4f, 5>, bones: array<vec4f, 36> }
@group(1) @binding(0) var<storage, read> people: array<Person>;
@group(1) @binding(1) var<storage, read> who: array<u32>;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) tint: vec4f,
    @location(3) own: vec3f,
    /// The dye, the part, and whose it is.
    @location(4) @interpolate(flat) kind: vec3u,
}

@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Out {
    let one = who[i];
    let part = material >> 12u;
    let body = people[one].form;
    // What somebody does not wear shrinks to nothing.
    if ((people[one].parts.x >> part) & 1u) == 0u { return Out(vec4f(0., 0., -1., 1.), vec3f(0.), vec3f(0., 1., 0.), vec4f(0.), vec3f(0.), vec3u(0u)); }
    let a = (material & 15u) * 3u;
    let b = ((material >> 4u) & 15u) * 3u;
    let w = uv.x;
    let r0 = mix(people[one].bones[a], people[one].bones[b], w);
    let r1 = mix(people[one].bones[a + 1u], people[one].bones[b + 1u], w);
    let r2 = mix(people[one].bones[a + 2u], people[one].bones[b + 2u], w);
    let v = vec4f(p, 1.);
    let q = vec3f(dot(r0, v), dot(r1, v), dot(r2, v)) * body.x;
    let m = normalize(vec3f(dot(r0.xyz, n.xyz), dot(r1.xyz, n.xyz), dot(r2.xyz, n.xyz)) + vec3f(0., 1e-5, 0.));
    let place = people[one].place;
    let s = sin(place.w);
    let c = cos(place.w);
    let rel = place.xyz + vec3f(q.x * c + q.z * s, q.y, q.z * c - q.x * s);
    let normal = vec3f(m.x * c + m.z * s, m.y, m.z * c - m.x * s);
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normal, tint, p, vec3u((material >> 8u) & 15u, part, one));
}

@fragment fn fragment(v: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let body = people[v.kind.z].form;
    if body.y < 1. && dither(v.clip.xy) >= body.y { discard; }
    var albedo = pow(v.tint.rgb, vec3f(2.2));
    var rough = 0.92;
    var metal = 0.;
    let dye = v.kind.x;
    let at = v.own.xy * 1.9 + v.own.z * vec2f(1.3, 0.7) + body.z * vec2f(3.7, 1.9);
    let grain = noise(at);
    if dye >= 1u && dye <= 5u { albedo *= people[v.kind.z].dyes[dye - 1u].rgb; }
    if dye == 1u { rough = 0.62; }
    if dye == 4u { rough = 0.86; }
    if dye == 6u { rough = 0.32; metal = 0.6; }
    if dye == 2u || dye == 3u || dye == 5u {
        // Folds and wear.
        albedo *= 0.8 + 0.4 * noise(vec2f(at.x * 1.7, at.y * 0.35)).y;
        // Checks and stripes for some shirts.
        let luck = fract(body.z * 57.3);
        if dye == 2u && luck < 0.35 {
            let lines = smoothstep(0.3, 0.42, abs(fract(v.own.y * 17.) - 0.5)) + select(0., smoothstep(0.3, 0.42, abs(fract(v.own.x * 17.) - 0.5)), luck < 0.2);
            albedo *= 1. - 0.24 * lines;
        }
        // The border of a Kullu shawl, and the band of a cap.
        if v.kind.y == 7u || v.kind.y == 4u {
            let low = select(v.own.y - 0.96, (v.own.y - 1.67) * 1.6, v.kind.y == 4u);
            if low < 0.12 {
                let across = atan2(v.own.x, v.own.z) * 9.;
                let zig = fract(across + abs(fract(low * 25.) - 0.5) * 2.);
                let hue = select(vec3f(0.62, 0.42, 0.08), select(vec3f(0.5, 0.05, 0.06), vec3f(0.06, 0.24, 0.12), fract(across * 0.25) > 0.5), zig > 0.55);
                albedo = mix(albedo, hue, 0.75 * step(0.25, zig));
            }
        }
    }
    albedo *= 0.9 + 0.2 * grain.w;
    let normal = normalize(v.normal) * select(-1., 1., front);
    var s = surface(v.rel, normal, albedo, rough);
    s.metal = metal;
    s.open = v.tint.a;
    if f.ground.x > 0. && f.below.w < 0.5 { s = soaked(s, f.ground.x * 0.4, 0.6); }
    return finish(lit(s), v.rel);
}
