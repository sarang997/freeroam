/// From the eye to the place that the corners are measured from.
@group(1) @binding(0) var<uniform> corner: vec4f;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    /// Metres along the road and to its left for the bore, across and up for walls.
    @location(2) at: vec2f,
    /// Metres above the road, up to 12.
    @location(3) up: f32,
    @location(4) @interpolate(flat) material: u32,
    /// Metres to the nearer mouth, up to 51.
    @location(5) deep: f32,
}

@vertex fn vertex(@location(0) position: vec3f, @location(1) normal: vec4f, @location(2) uv: vec2f, @location(3) colour: vec4f, @location(4) material: u32) -> Out {
    let rel = corner.xyz + position;
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normal.xyz, uv, colour.a * 12., material, colour.r * 51.);
}

/// Light of the lamps under the roof on a place in the bore, `aside` and `up` in metres. `n` is its normal, across and up.
fn lamps_above(along: f32, aside: f32, up: f32, n: vec2f, half_: f32) -> f32 {
    var sum = 0.;
    let first = floor((along - 0.7) / 12.);
    for (var k = 0; k < 2; k++) {
        let z = (first + f32(k)) * 12. + 0.7 - along;
        for (var s = -1.; s < 2.; s += 2.) {
            let to = vec3f(s * (half_ - 0.6) - aside, 4.05 - up, z);
            let d2 = dot(to, to) + 0.25;
            sum += max(dot(to.xy, n), 0.) / sqrt(d2) / (1. + d2 * 0.16);
        }
    }
    return sum;
}

/// Dressed stone in courses, each block a little different.
fn masonry(at: vec2f, pixel: f32) -> vec4f {
    let row = floor(at.y / 0.46);
    let x = at.x / 0.92 + fract(row * 0.5) + 0.23 * sin(row * 12.9);
    let block = vec2f(floor(x), row);
    let q = vec2f((0.5 - abs(fract(x) - 0.5)) * 0.92, (0.5 - abs(fract(at.y / 0.46) - 0.5)) * 0.46);
    let edge = min(q.x, q.y);
    let joint = (1. - smoothstep(0.012, 0.035 + pixel, edge)) * (1. - smoothstep(0.03, 0.12, pixel));
    let luck = hash22(block);
    let tone = mix(0.78, 1.18, luck.x) * mix(1., 0.42, joint);
    let hue = mix(vec3f(0.23, 0.215, 0.19), vec3f(0.17, 0.175, 0.18), luck.y);
    return vec4f(hue * tone, joint);
}

@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let part = v.material & 15u;
    if part == 0u || part == 1u || part == 5u { known_depth = v.deep; } else { outdoors = true; }
    let far = length(v.rel);
    let pixel = max(length(dpdx(v.rel)), length(dpdy(v.rel)));
    let n = normalize(v.normal);
    let w = wrapped(v.rel);
    let lie = select(w.x, w.z, abs(n.x) > abs(n.z));
    let on = select(vec2f(lie, w.y), w.xz, abs(n.y) > 0.6);
    let broad = noise(on / 16.);
    let fine = noise(on / 4.);
    let shut = shut_in(v.rel);
    // Lamps burn all day, but nobody sees that where the sun reaches.
    let burning = 1.25 * mix(0.25, 1., shut);
    if part == 5u {
        return finish(vec3f(1., 0.71, 0.38) * mix(1.6, 5., shut), v.rel);
    }
    if part == 1u {
        let half_ = f32(v.material >> 8u) / 100.;
        var s = surface(v.rel, n, vec3f(0.10, 0.095, 0.088), 0.92);
        s = roadway(s, vec4f(v.at.y, v.at.x, abs(v.at.y) - half_, f32((v.material >> 4u) & 7u)), w, far, pixel);
        s.glow = s.albedo * TUNNEL_LAMPS * lamps_above(v.at.x, v.at.y, 0., vec2f(0., 1.), half_ + 0.75) * burning;
        return finish(lit(s), v.rel);
    }
    if part == 0u {
        // Lime wash to shoulder height, sooty concrete above, joints between the rings, and water that has found a way in.
        let aside = v.at.y;
        let high = smoothstep(2.05, 2.12 + pixel, v.up);
        let ring = abs(fract(v.at.x / 6. + 0.5) - 0.5) * 6.;
        let joint = (1. - smoothstep(0.03, 0.06 + pixel, ring)) * saturate1(0.12 / max(pixel, 0.12));
        let grime = noise(vec2f(v.at.x / 36., v.up / 9. + aside * 0.03));
        let leak = smoothstep(0.62, 0.8, noise(vec2f(v.at.x / 9., v.up / 70. + 0.3)).y);
        var colour = mix(vec3f(0.56, 0.53, 0.45), vec3f(0.27, 0.255, 0.23), high);
        colour *= mix(0.72, 1.12, grime.x) * (1. - 0.45 * joint) * (1. - 0.4 * leak * smoothstep(0.35, 0.7, grime.y));
        // Spray from wheels, and a painted band that shows where the wall is.
        colour *= mix(0.42, 1., smoothstep(0., 0.9, v.up + grime.z * 0.4));
        let band = smoothstep(0.02 + pixel, 0., abs(v.up - 1.15) - 0.13);
        let stripe = step(0.5, fract(v.at.x / 4.));
        colour = mix(colour, mix(vec3f(0.05), vec3f(0.62, 0.42, 0.05), stripe) * (0.7 + 0.4 * grime.y), band * 0.85);
        let half_ = max(abs(aside), 0.1);
        var s = surface(v.rel, n, colour, 0.8);
        let across = select(vec2f(-aside, 3.1 - v.up), vec2f(-sign(aside), 0.), v.up < 3.1);
        // The opening is as wide as the walls stand apart, which the arch does not know. The nearest mouth does.
        s.glow = colour * TUNNEL_LAMPS * lamps_above(v.at.x, aside, v.up, normalize(across), max(half_, f.bore_at[0].w)) * burning;
        return finish(lit(s), v.rel);
    }
    var s = surface(v.rel, n, vec3f(0.3), 0.93);
    let wash = noise(vec2f(lie / 1.9, w.y / 38.)).y;
    if part == 2u {
        let stone = masonry(v.at, pixel);
        s.albedo = stone.rgb * (0.62 + 0.75 * broad.x) * (0.8 + 0.4 * fine.w);
        s.normal = normalize(n + vec3f(fine.x - 0.5, fine.y - 0.5, fine.z - 0.5) * 0.35 * (1. - smoothstep(20., 90., far)));
        s.open = 1. - 0.35 * stone.a;
    } else if part == 3u {
        let stripe = step(0.5, fract(v.at.x / 1.6));
        s.albedo = mix(vec3f(0.045), vec3f(0.62, 0.42, 0.05), stripe) * (0.7 + 0.5 * broad.y);
        s.rough = 0.7;
    } else {
        s.albedo = vec3f(0.34, 0.325, 0.295) * (0.62 + 0.65 * broad.x) * (0.85 + 0.3 * fine.w);
    }
    // Rain leaves dark streaks, and moss holds on to what is level.
    s.albedo *= mix(1., 0.62, smoothstep(0.5, 0.78, wash) * smoothstep(0.5, 0.2, abs(n.y)));
    let moss = smoothstep(0.5, 0.72, broad.z + 0.25 * max(n.y, 0.)) * (1. - shut);
    s.albedo = mix(s.albedo, vec3f(0.06, 0.078, 0.032) * (0.6 + fine.y), moss * select(0.35, 0.75, n.y > 0.4));
    if f.ground.x > 0. { s = soaked(s, f.ground.x * (1. - shut), 0.8); }
    let fresh = snowed(v.rel, n) * (1. - shut);
    s.albedo = mix(s.albedo, vec3f(0.82, 0.86, 0.92), fresh);
    return finish(lit(s), v.rel);
}
