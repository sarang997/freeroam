// Model-space folds survive LOD changes. Depth is signed to select the
// panel axis, so even a corner hit pushes in along the contact normal.
fn buckle(p: vec3f, hit: vec4f) -> vec3f {
    let side = hit.w < 0.;
    let depth = abs(hit.w);
    let d = p - hit.xyz;
    let axis = select(vec3f(0., 0., sign(hit.z)), vec3f(sign(hit.x), 0., 0.), side);
    let along = dot(d, axis);
    let across = select(d.x, d.z, side);
    let span = 0.85 + depth * 1.65;
    let zone = vec3f(along * 1.20, d.y * 1.18, across * select(0.88, 0.73, side)) / span;
    let pressure = depth * (1. - smoothstep(0.03, 1., dot(zone, zone)));
    // A compressed bumper pushes the panel behind it into an upward ridge.
    let seam = 1. - smoothstep(0., 0.32, abs(along + 0.32 + 0.11 * across));
    let lift = seam * smoothstep(-0.28, 0.18, d.y) * 0.23 - 0.04;
    let ridge = 1. - smoothstep(0., 0.17, abs(d.y + 0.13 - across * 0.18 + abs(across) * 0.28));
    return pressure * (vec3f(0., lift, 0.) - axis * (0.96 - seam * 0.11 - ridge * 0.30));
}

fn bent(p: vec3f, hits: array<vec4f, 2>) -> vec3f {
    var q = p;
    if hits[0].w != 0. { q += buckle(p, hits[0]); }
    if hits[1].w != 0. { q += buckle(p, hits[1]); }
    return q;
}

// Thin stress cracks run outwards from a bent window surround.
fn cracks(d: vec3f, hit: vec4f) -> f32 {
    let energy = smoothstep(0.18, 0.34, abs(hit.w));
    if energy == 0. || dot(d, d) > 1. { return 0.; }
    let uv = vec2f(select(d.x, d.z, hit.w < 0.), d.y - 0.22);
    let radius = length(uv);
    let wave = noise(uv * 0.82).x;
    let angle = atan2(uv.y, uv.x + 0.0001) + (wave - 0.5) * 0.18;
    let spoke = abs(sin(angle * 5. + 1.35 * sin(3. * angle) + 0.37 * sin(8. * angle))) * radius;
    let web = abs(fract(radius * 14. + wave * 1.23 + 0.28 * sin(angle * 5.)) - 0.5);
    let lines = max(1. - smoothstep(0.003, 0.017, spoke),
        (1. - smoothstep(0.016, 0.056, web)) * (1. - smoothstep(0.07, 0.23, radius)));
    return energy * lines * (1. - smoothstep(0.10, 0.41 + sin(angle * 7.) * 0.14, radius));
}

// Worn trails across the impact centre, exposed primer and dulled lenses.
fn scrape(panel: Surface, p: vec3f, hit: vec4f, glass: bool) -> Surface {
    var s = panel;
    let d = p - hit.xyz;
    let depth = abs(hit.w);
    let span = 0.36 + depth * 1.62;
    let r = length(d * vec3f(1., 1.55, 1.)) / span;
    if r < 1. {
        let plane = vec2f(select(d.x, d.z, hit.w < 0.), d.y);
        let streak = noise(plane * vec2f(0.47, 3.83) + 0.61).x;
        let scar = smoothstep(0., 0.18, depth) * (1. - smoothstep(0.12, 1., r));
        let abrasion = scar * smoothstep(0.42, 0.81, streak + scar * 0.13);
        let steel = mix(vec3f(0.032, 0.027, 0.023), vec3f(0.43, 0.42, 0.39), smoothstep(0.53, 0.79, streak));
        s.albedo = mix(s.albedo, select(steel, vec3f(0.135,0.18,0.19), glass), abrasion);
        s.rough = mix(s.rough, 0.87, abrasion);
        s.glow *= 1. - smoothstep(0.16, 0.69, scar);
        s.open *= 1. - 0.38 * scar;
    }
    if glass {
        let splinter = cracks(d, hit);
        s.albedo = mix(s.albedo, vec3f(0.66, 0.75, 0.78), splinter);
        s.rough = mix(s.rough, 0.82, splinter);
    }
    return s;
}

// Follow the changing slope of the panel, even where the model's original
// normals were smooth. Only run for damaged bodies.
fn bent_normal(p: vec3f, n: vec3f, q: vec3f, hits: array<vec4f, 2>) -> vec3f {
    let axis = select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(n.y) > 0.9);
    let tangent = normalize(cross(axis, n)) * 0.025;
    let bitangent = cross(n, tangent);
    let a = bent(p + tangent, hits) - q;
    let b = bent(p + bitangent, hits) - q;
    return normalize(cross(a, b) + n * 0.000001);
}
