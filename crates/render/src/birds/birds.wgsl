struct Bird { x: vec4f, y: vec4f, z: vec4f, wings: vec4f, pose: vec4f, looks: vec4f }
@group(1) @binding(0) var<storage, read> birds: array<Bird>;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) tint: vec4f,
    @location(3) @interpolate(flat) part: u32,
    @location(4) @interpolate(flat) bird: u32,
}

/// The second place of a corner, ten bits a coordinate.
fn other_place(packed: u32) -> vec3f {
    let v = vec3i(i32(packed << 22u), i32(packed << 12u), i32(packed << 2u)) >> vec3u(22u);
    return vec3f(v) / 511. * 1.6;
}

@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) packed: u32, @builtin(instance_index) i: u32) -> Out {
    let b = birds[i];
    let part = u32(round(n.w * 127.));
    // Beat, strength, how far the wings are open, and how high they are held.
    let beat = b.wings.x;
    let effort = b.wings.y;
    let spread = b.wings.z;
    let stands = b.pose.x;
    var q = p;
    var normal = n.xyz;
    let alt = other_place(packed);
    if part == 1u {
        let side = sign(p.x);
        // The arm leads, and the hand follows late and farther.
        let shoulder = 0.09;
        let wrist = 0.42;
        let arm = b.wings.w * 0.6 + effort * (sin(beat) * 0.62 + 0.12);
        let hand = arm + b.wings.w * 0.4 - 0.1 * (1. - effort) + effort * (sin(beat - 0.95) * 0.62 - 0.1);
        // Drawn in on the way up.
        let drawn = 1. - effort * max(0., cos(beat)) * 0.2;
        let r = max(0., abs(p.x) - shoulder);
        let inner = min(r, wrist);
        let outer = (r - inner) * drawn;
        q = vec3f(side * (min(abs(p.x), shoulder) + inner * cos(arm) + outer * cos(hand)), p.y + inner * sin(arm) + outer * sin(hand), p.z - outer * (1. - drawn) * 1.4);
        // Feathers give way at the back.
        q.y -= uv.y * uv.x * cos(beat) * effort * 0.09;
        let lean = select(arm, hand, r > wrist);
        normal = vec3f(-side * sin(lean), cos(lean), uv.y * cos(beat) * effort * 0.35);
        let fold = 1. - smoothstep(0., 1., spread);
        q = mix(q, alt, fold);
        normal = normalize(mix(normal, vec3f(side, 0.55, 0.), fold));
    } else if part == 2u {
        q = mix(p, alt, select(b.pose.y, 1. - stands, b.looks.y > 0.5));
    } else if part == 3u {
        q = mix(alt, p, stands);
    } else if part == 4u {
        q = mix(p, alt, spread * (0.35 + 0.65 * max(b.pose.w, effort * 0.3)));
    }
    if part != 3u {
        // The body rises between two strokes, leans up while it stands, and down to feed.
        q.y -= sin(beat) * effort * spread * 0.05;
        let c = cos(b.pose.z);
        let s = sin(b.pose.z);
        q = vec3f(q.x, q.y * c + q.z * s, q.z * c - q.y * s);
        normal = vec3f(normal.x, normal.y * c + normal.z * s, normal.z * c - normal.y * s);
    }
    let at = vec4f(q, 1.);
    let rel = vec3f(dot(b.x, at), dot(b.y, at), dot(b.z, at));
    let world = normalize(vec3f(dot(b.x.xyz, normal), dot(b.y.xyz, normal), dot(b.z.xyz, normal)));
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, world, tint, part, i);
}

@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let b = birds[v.bird];
    let thin = v.part == 1u || v.part == 4u;
    var normal = normalize(v.normal);
    var colour = pow(v.tint.rgb, vec3f(2.2)) * b.looks.x;
    // Feathers are seen from both sides, and are paler below.
    if dot(normal, v.rel) > 0. {
        normal = -normal;
        if thin { colour = mix(colour, vec3f(0.62, 0.6, 0.57), b.looks.z); }
    }
    var s = surface(v.rel, normal, colour, 0.72);
    s.open = v.tint.a;
    // The sun shines through open wings.
    s.through = select(0., 0.45 * b.wings.z, thin);
    return finish(lit(s), v.rel);
}
