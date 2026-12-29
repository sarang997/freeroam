struct Part { x: vec4f, y: vec4f, z: vec4f, paint: vec4f, lamps: vec4f, more: vec4f, dents: array<vec4f, 2> }
@group(1) @binding(0) var<storage, read> parts: array<Part>;
@group(1) @binding(1) var atlas: texture_2d_array<f32>;

@group(1) @binding(2) var fleet_art: texture_2d_array<f32>;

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
}
@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Out {
    let m = parts[i];
    var q = vec4f(bent(p, m.dents), 1.);
    if m.more.z >= 8. {
        // The front foot lifts and the arms swing in opposition.
        let stride = sign(p.x) * m.more.w;
        let leg = 1. - smoothstep(0.07, 0.86, p.y);
        q.z += stride * (leg * 0.24 - smoothstep(0.15, 0.25, abs(p.x)) * 0.12);
        q.y += leg * max(0., stride) * 0.085;
    }
    let rel = vec3f(dot(m.x, q), dot(m.y, q), dot(m.z, q));
    // The fourth byte holds what rounding took from the other three.
    let extra = u32(i32(round(n.w * 127.)) & 255);
    var fine = n.xyz + (vec3f(f32(extra & 7u) - 3.5, f32((extra >> 3u) & 7u) - 3.5, (f32(extra >> 6u) - 1.5) * 2.) / 8.) / 127.;
    if m.dents[0].w != 0. { fine = bent_normal(p, fine, q.xyz, m.dents); }
    let normal = normalize(vec3f(dot(m.x.xyz, fine), dot(m.y.xyz, fine), dot(m.z.xyz, fine)));
    let b = vec4u(material & 255u, (material >> 8u) & 255u, (material >> 16u) & 255u, material >> 24u);
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normal, uv, tint, p, vec2f(f32(b.x) / 255., select(f32(b.y) / 255., f32(b.y), b.z == 2u || b.z == 9u)), b.z, i);
}

fn shaded(v: Out) -> vec4f {
    let part = parts[v.part];
    // Fleet tags 6..12 are solid, lacquer, glass, light, artwork, plate and lorry board.
    // The lower four flag bits remain trim and boarding, the next four
    // select one of sixteen registrations in each plate colour.
    let flags = u32(part.more.w);
    let fleet = v.kind >= 6u;
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    var picture = vec3f(1.);
    if !fleet {
        picture = textureSampleGrad(atlas, smooth_clamp, v.uv, 0, dx, dy).rgb;
    } else if v.kind == 8u || v.kind >= 10u {
        let plate = (flags >> 4u) & 15u;
        let offset = vec2f(f32(plate & 3u) / 4., f32(plate >> 2u) / 16.);
        var uv = v.uv + select(vec2f(0.), offset, v.kind == 11u);
        // Three signwriters' boards occupy consecutive cells on one row.
        if v.kind == 12u { uv.x += 0.25 * f32((flags & 7u) % 3u); }
        picture = textureSampleGrad(fleet_art, smooth_clamp, uv, 0, dx, dy).rgb;
        // Parked vehicles have all circuits off and empty seats.
        if v.kind == 8u && part.lamps.x == 0. { picture = vec3f(0.045, 0.075, 0.10); }
    }
    let base = pow(v.tint.rgb, vec3f(2.2)) * picture;
    let wheel = part.more.y > 0.5;
    let lacquer = v.kind == 1u || v.kind == 7u;
    let glass = v.kind == 3u || v.kind == 8u;
    let lamp = v.kind == 2u || v.kind == 9u;
    // Dust gathers low down and in sheltered corners, and is wiped off windows.
    let patches = noise(v.own.xz * 0.31 + v.own.y * 0.23 + part.paint.w).x;
    let low = 1. - smoothstep(0.2, 1.7, v.own.y);
    var film = clamp((low * low * 0.6 + (1. - v.tint.a) * 0.3 + 0.05) * (patches * 0.8 + 0.5) * part.paint.w, 0., 0.8);
    if wheel { film = part.paint.w * 0.35 * (patches * 0.5 + 0.75); }
    if glass { film *= 0.25; }
    if lamp { film = 0.; }
    var clean = select(base, base * part.paint.rgb, lacquer);
    let model = u32(part.more.z);
    let trim = flags & 7u;
    if v.kind == 5u {
        clean = pow(v.tint.rgb, vec3f(2.2));
    } else if model >= 7u {
        if v.own.y > 0.68 && v.own.y < 1.35 { clean *= 0.45 + part.paint.rgb; }
    } else if !fleet && !wheel && !lamp && !glass {
        // A coach's painted waist, contrasting cab roofs and a taxi stripe.
        // Use model coordinates so the pattern survives a change of mesh.
        let y = v.own.y;
        let side = abs(v.normal.y) < 0.55;
        if model == 0u && side && abs(v.own.x) > 1.12 && y > 0.74 && y < 1.43 {
            let ribbon = y - 0.13 * sin(v.own.z * 0.92 + f32(trim));
            let band = select(part.paint.rgb, vec3f(0.92, 0.8, 0.54), abs(ribbon - 1.12) < 0.047 || abs(ribbon - 0.98) < 0.018);
            clean = mix(clean, band, 0.82);
        }
        if model == 1u && v.own.z < 0.5 && y > 2.18 && trim < 5u {
            clean = mix(clean, select(vec3f(0.085,0.15,0.14),vec3f(0.1,0.2,0.32),trim < 2u),0.52);
        }
        if v.kind == 1u && model >= 2u && model <= 4u {
            if trim == 4u && y > select(1.74,1.31,model==3u) { clean *= 0.16; }
            if trim == 5u && abs(v.own.x) > 0.71 && abs(y-0.83) < 0.046 { clean = vec3f(0.96,0.49,0.035); }
        }
    }
    var s = surface(v.rel, normalize(v.normal), mix(clean, vec3f(0.235, 0.195, 0.145), film), mix(v.finish.x, 0.95, film));
    s.metal = select(v.finish.y * (1. - film), 0., lamp || glass);
    s.open = v.tint.a;
    if lamp {
        let circuit = u32(v.finish.y) & 3u;
        // The left is toward +X. Indicators and reversing lamps are the third and fourth circuit.
        let amber = select(part.lamps.w, part.lamps.z, v.own.x > 0.);
        let white = select(0.02, 2.6, (u32(part.more.w) & 256u) != 0u);
        s.glow = base * select(select(white, amber, circuit == 3u), select(part.lamps.y, part.lamps.x, circuit == 0u), circuit < 2u);
    }
    // The entry is on the left in India. Reveal the recessed steps while
    // stopped, keeping the marker lights and wheel arches intact.
    if model == 0u && (flags & 8u) != 0u && !wheel && !lamp && v.own.x > 1.08 &&
        abs(v.own.z - 3.35) < 0.43 && v.own.y > 0.46 && v.own.y < 2.5 {
        let stair = 1. - smoothstep(0.018,0.035,abs(fract((v.own.y - 0.46)*4.)-0.5));
        let tread = stair * (1. - step(1.2,v.own.y));
        s.albedo = vec3f(0.019,0.021,0.023) + vec3f(0.45,0.32,0.09)*tread;
        s.glow = vec3f(0.16,0.1,0.04) * tread;
        s.rough = 0.93;
    }
    if part.dents[0].w != 0. { s = scrape(s, v.own, part.dents[0], glass); }
    if part.dents[1].w != 0. { s = scrape(s, v.own, part.dents[1], glass); }
    if f.ground.x > 0. { s = soaked(s, f.ground.x, film); }
    var colour = lit(s);
    let far = dot(v.rel, v.rel);
    if (lacquer || glass) && far < 22500. {
        // Lacquer and windows mirror the sky.
        let eye = -normalize(v.rel);
        let nv = saturate1(dot(s.normal, eye));
        let gloss = (0.04 + 0.96 * pow(1. - nv, 5.)) * (1. - film) * v.tint.a * (1. - smoothstep(14400., 22500., far));
        colour = colour * (1. - gloss) + mirrored(reflect(-eye, s.normal), select(0.08, 0.03, glass)) * gloss * hills(v.rel).y;
    }
    return finish(colour, v.rel);
}
@fragment fn fragment(v: Out) -> @location(0) vec4f { return shaded(v); }
@fragment fn fading_fragment(v: Out) -> @location(0) vec4f {
    let colour = shaded(v);
    let fade = parts[v.part].more.x;
    let d = dither(v.clip.xy);
    if select(d < 1. + fade, d >= fade, fade >= 0.) { discard; }
    return colour;
}
