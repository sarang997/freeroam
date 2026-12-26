@group(1) @binding(0) var scans: texture_2d_array<f32>;

fn turned(p: vec3f, yaw: f32) -> vec3f {
    let s = sin(yaw);
    let c = cos(yaw);
    return vec3f(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
}

// ---- boulders ----

struct Rock { @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) normal: vec3f, @location(2) tint: vec4f, @location(3) @interpolate(flat) look: vec2f }
@vertex fn rock_vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(3) tint: vec4f, @builtin(instance_index) i: u32) -> Rock {
    let d = drawn(i);
    let half_ = bitcast<f32>(d.it.a);
    let size = vec3f(half_, d.it.scale, half_);
    let yaw = bitcast<f32>(d.it.b);
    let rel = d.rel + turned(p * size, yaw);
    return Rock(f.clip_from_rel * vec4f(rel, 1.), rel, turned(normalize(n.xyz / size), yaw), tint, vec2f(d.fade, bitcast<f32>(d.it.c)));
}
@fragment fn rock_fragment(v: Rock) -> @location(0) vec4f {
    if faded(v.look.x, v.clip.xy) { discard; }
    let w = wrapped(v.rel);
    let n = normalize(v.normal);
    let k = pow(abs(n), vec3f(4.));
    let share = k / (k.x + k.y + k.z);
    let t = textureSample(scans, smooth_repeat, w.zy / 2., 1) * share.x + textureSample(scans, smooth_repeat, w.xz / 2., 1) * share.y + textureSample(scans, smooth_repeat, w.xy / 2., 1) * share.z;
    let tone = mix(vec3f(0.20, 0.19, 0.18), vec3f(0.34, 0.31, 0.27), v.look.y);
    let moss = smoothstep(0.55, 0.95, n.y) * smoothstep(0.45, 0.65, noise(w.xz / 8.).x);
    var s = surface(v.rel, n, mix(tone * (0.45 + 1.1 * t.b), vec3f(0.10, 0.12, 0.045), moss * 0.55) * v.tint.rgb, 0.9);
    s.normal = normalize(n + (t.rgr - 0.5) * vec3f(0.9, 0.2, 0.9));
    s.open = v.tint.a * t.a;
    if f.ground.x > 0. { s = soaked(s, f.ground.x, 0.8); }
    return finish(lit(s), v.rel);
}

// ---- houses and roadworks ----

struct Block {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    /// Metres from the middle of the ground floor, or from the foot of an item.
    @location(1) at: vec3f,
    @location(2) @interpolate(flat) part: u32,
    @location(3) @interpolate(flat) data: vec3u,
    @location(4) @interpolate(flat) yaw: f32,
    /// As in the template, for telling the faces apart.
    @location(5) @interpolate(flat) side: vec3f,
    @location(6) @interpolate(flat) fade: f32,
}
const STOREY = 3.1;
fn seed_of(data: vec3u, k: f32) -> f32 { return fract(sin(f32(data.z >> 16u) * 0.137 + k * 12.99) * 4375.85); }

@vertex fn block_vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(4) part: u32, @builtin(instance_index) i: u32) -> Block {
    let d = drawn(i);
    let data = vec3u(d.it.a, d.it.b, d.it.c);
    let yaw = select(f32(data.z & 0xfffu) / 4096., f32(data.z & 0xffffu) / 65535., part == 8u) * 2. * PI;
    let size = vec2f(f32(data.x & 0xffffu), f32(data.x >> 16u)) * 0.01;
    var at: vec3f;
    if part == 8u {
        let long = f32(data.y & 0xffffu) * 0.01;
        let climb = f32(i32(data.y) >> 16u) / 10000.;
        let kind = (data.z >> 16u) & 15u;
        at = vec3f(p.x * size.x * 0.5, p.y * size.y, p.z * long * 0.5);
        // The deck of a bridge hangs below the road.
        if kind == 0u { at.y -= size.y - 0.015; }
        at.y += at.z * climb / sqrt(1. + climb * climb);
    } else {
        let foot = f32(data.y & 0xfffu) * 0.01;
        let floors = f32((data.y >> 12u) & 15u);
        let style = (data.y >> 16u) & 15u;
        let roof = (data.y >> 28u) & 3u;
        let along = (data.y >> 31u) != 0u;
        let top = floors * STOREY;
        let half_ = size * 0.5;
        switch part {
            case 0u: { at = vec3f(p.x * half_.x, mix(-foot - 0.4, top, p.y), p.z * half_.y); }
            // The slab of a flat roof and its parapet.
            case 1u: {
                let out = select(0.3, 0.08, style == 4u);
                at = vec3f(p.x * (half_.x + out * (1. - p.y)), top - 0.05 + p.y * 0.75, p.z * (half_.y + out * (1. - p.y)));
            }
            case 3u, 4u: {
                let pitch = f32((data.z >> 12u) & 15u) / 16.;
                let shed = roof == 3u;
                let hip = roof == 2u;
                // Half of its length along the ridge and across it.
                let l = select(half_.yx, half_, along || shed);
                let over = select(vec2f(0.6, select(0.75, 1.7, style == 3u)), vec2f(0.), part == 4u && !hip);
                var u = p.x * (l.x + select(over.x, over.y, hip));
                var v = p.z * (l.y + over.y);
                let rise = select(l.y * pitch, size.y * pitch * 0.45, shed);
                var y = mix(-over.y * select(pitch, 0., shed), rise, p.y);
                if p.y > 0.5 {
                    if hip { u = sign(p.x) * max(l.x - l.y, 0.); y = min(l.x, l.y) * pitch; }
                    if shed { v = l.y; }
                }
                at = select(vec3f(v, top + 0.12 + y, -u), vec3f(u, top + 0.12 + y, v), along || shed);
            }
            // Timber houses have a wooden gallery around the upper floor. Others have a balcony in front.
            case 5u: {
                let low = top - select(0.95, STOREY - 0.1, style == 3u) - select(STOREY - 1.05, 0., style == 3u);
                let wide = select(vec2f(half_.x * 0.8, half_.y + 0.95), half_ + 0.85, style == 3u);
                let high = select(0.95, STOREY - 0.15, style == 3u);
                at = vec3f(p.x * wide.x, low + p.y * high, select(half_.y + 0.45 + p.z * 0.5, p.z * wide.y, style == 3u));
                if floors < 2. { at = vec3f(0., top, 0.); }
            }
            default: {
                at = vec3f((seed_of(data, 1.) - 0.5) * half_.x + p.x * 0.55, top + 0.15 + p.y * 1.45, (seed_of(data, 2.) - 0.5) * half_.y + p.z * 0.55);
                if style == 4u { at = vec3f(0., top, 0.); }
            }
        }
    }
    let rel = d.rel + turned(at, yaw);
    // The ends of a hipped roof are roof as well.
    let kind = select(part, 3u, part == 4u && ((data.y >> 28u) & 3u) == 2u);
    return Block(f.clip_from_rel * vec4f(rel, 1.), rel, at, kind, data, yaw, n.xyz, d.fade);
}

fn wall_paint(style: u32, data: vec3u) -> vec3f {
    let c = PAINTS[(data.y >> 20u) & 15u] * (0.84 + 0.18 * seed_of(data, 4.));
    // Stone laced with beams is darker than any plaster.
    if style == 3u { return vec3f(0.33, 0.30, 0.26); }
    return c * 0.86;
}
fn tin(data: vec3u) -> vec3f { return SHEETS[(data.y >> 24u) & 15u]; }

@fragment fn block_fragment(v: Block) -> @location(0) vec4f {
    if faded(v.fade, v.clip.xy) { discard; }
    let around = cross(dpdy(v.rel), dpdx(v.rel));
    let flat_ = around / max(length(around), 1e-12);
    let face = select(-flat_, flat_, dot(flat_, v.rel) < 0.);
    let w = wrapped(v.rel);
    let far = length(v.rel);
    let lean = abs(face.x) > abs(face.z);
    let wall = select(w.xy, w.zy, lean);
    let dirt = noise(vec2f(wall.x / 8., wall.y / 16.));
    let grit = select(textureSample(scans, smooth_repeat, wall / 2., 1), textureSample(scans, smooth_repeat, w.xz / 2., 1), abs(face.y) > 0.6);
    var s = surface(v.rel, face, vec3f(0.4), 0.9);

    if v.part == 8u {
        let kind = (v.data.z >> 16u) & 15u;
        let size = vec2f(f32(v.data.x & 0xffffu), f32(v.data.x >> 16u)) * 0.01;
        s.albedo = vec3f(0.36, 0.345, 0.32) * (0.65 + 0.7 * grit.b) * (0.8 + 0.4 * dirt.x);
        if kind == 0u && face.y > 0.8 {
            // The road goes on over the bridge.
            let n = noise(w.xz / 8.);
            var tar = vec3f(0.105, 0.102, 0.098) * (0.75 + 0.5 * n.y) * (0.8 + 0.4 * noise(w.xz).w);
            let edge = size.x * 0.5 - abs(v.at.x);
            let along = f32(v.data.z >> 20u) / 7. + v.at.z;
            let px = max(length(dpdx(v.rel)), length(dpdy(v.rel)));
            let white = max(smoothstep(0.06 + px * 0.5, 0.05 - px * 0.3, abs(edge - 0.8)), smoothstep(0.06 + px * 0.5, 0.05 - px * 0.3, abs(v.at.x)) * step(abs(fract(along / 9.) - 0.5), 0.17));
            s.albedo = mix(tar, vec3f(0.55, 0.54, 0.51), white * 0.75);
            s.albedo = mix(s.albedo, vec3f(0.2, 0.17, 0.13), smoothstep(0.6, 0.1, edge) * 0.6);
            s.rough = 0.8;
        }
        if kind == 5u {
            // Crash barrier: a ribbed steel band on posts.
            let up = v.at.y / size.y;
            let post = abs(fract(v.at.z / 2.) - 0.5) < 0.035;
            if up < 0.5 && !post { discard; }
            s.albedo = vec3f(0.50, 0.51, 0.52) * (0.75 + 0.35 * dirt.x);
            s.metal = 0.75;
            s.rough = 0.42;
            s.normal = normalize(face + vec3f(0., cos(up * 26.) * 0.55, 0.));
        }
        if kind == 1u {
            let bars = abs(fract(v.at.z / 0.4) - 0.5) < 0.1 || v.at.y > size.y - 0.12 || abs(fract(v.at.z / 2.) - 0.5) < 0.05;
            if !bars { discard; }
            s.albedo = mix(vec3f(0.55, 0.53, 0.48), vec3f(0.4, 0.09, 0.05), step(0.5, fract(v.at.z / 4.)) * step(size.y - 0.12, v.at.y));
            s.rough = 0.6;
        }
        if kind == 6u {
            // Dry stone parapet with whitewashed blocks, as the road builders leave them.
            let block = fract(v.at.z / 1.6);
            let joint = smoothstep(0.02, 0.05, min(block, 1. - block));
            s.albedo = mix(vec3f(0.12), s.albedo * mix(vec3f(1.), vec3f(1.55, 1.5, 1.4), step(0.5, fract(v.at.z / 3.2)) * 0.8), joint);
        }
        s.normal = normalize(s.normal + (grit.rgr - 0.5) * vec3f(0.5, 0.15, 0.5) * (1. - s.metal));
        if f.ground.x > 0. { s = soaked(s, f.ground.x, 0.7); }
        return finish(lit(s), v.rel);
    }

    let style = (v.data.y >> 16u) & 15u;
    let shop = ((v.data.y >> 30u) & 1u) != 0u;
    let floors = f32((v.data.y >> 12u) & 15u);
    let size = vec2f(f32(v.data.x & 0xffffu), f32(v.data.x >> 16u)) * 0.01;
    let paint = wall_paint(style, v.data);
    let wood = vec3f(0.155, 0.085, 0.045) * (0.7 + 0.6 * noise(vec2f(wall.x / 1., wall.y / 16.)).y);
    s.albedo = paint * (0.72 + 0.56 * grit.b);
    // Rain streaks and splashed mud.
    s.albedo *= mix(1., 0.62, smoothstep(0.45, 0.8, dirt.y) * 0.7) * mix(0.6, 1., smoothstep(-0.2, 1.1, v.at.y + dirt.x * 0.6));
    s.normal = normalize(face + (grit.rgr - 0.5) * vec3f(0.35, 0.1, 0.35));

    if v.part == 0u && v.at.y > 0. {
        let sideways = abs(v.side.x) > 0.5;
        let across = select(size.x, size.y, sideways);
        let along = select(v.at.x, v.at.z, sideways) + across * 0.5;
        let bays = max(floor(across / 2.9), 1.);
        let bay = along / across * bays;
        let x = (fract(bay) - 0.5) * across / bays;
        let storey = floor(v.at.y / STOREY);
        let y = v.at.y - storey * STOREY;
        let id = hash21(vec2f(floor(bay) + storey * 13. + select(0., 57., sideways), f32(v.data.z >> 16u) * 0.31));
        let front = v.side.z > 0.5;
        if style == 3u {
            // Courses of stone laced with cedar beams.
            let course = fract(v.at.y / 0.55);
            let beam = step(course, 0.26);
            s.albedo = mix(s.albedo * (0.7 + 0.6 * grit.a), wood * 1.3, beam);
        }
        if style == 1u {
            let row = floor(v.at.y / 0.085);
            let b = vec2f(fract(along / 0.24 + row * 0.5), fract(v.at.y / 0.085));
            let mortar = 1. - smoothstep(0.03, 0.08, b.x) * smoothstep(0.08, 0.2, b.y);
            s.albedo = mix(s.albedo, vec3f(0.33, 0.31, 0.28), mortar * (1. - smoothstep(8., 30., far)));
        }
        let ground_shop = shop && front && storey == 0.;
        if ground_shop {
            // Rolling shutters under a painted board, some of them open.
            let inside = abs(x) < across / bays * 0.5 - 0.12;
            if y > 2.45 && y < 2.98 {
                s.albedo = mix(vec3f(0.42, 0.07, 0.05), vec3f(0.05, 0.13, 0.33), step(0.5, id));
                let letters = step(0.45, noise(vec2f(along / 3., y / 1.2 + id)).y) * step(abs(y - 2.71), 0.13);
                s.albedo = mix(s.albedo, vec3f(0.65, 0.6, 0.42), letters);
                s.rough = 0.5;
            } else if inside && y < 2.4 {
                if id > 0.55 {
                    s.albedo = mix(vec3f(0.28, 0.33, 0.36), vec3f(0.2, 0.28, 0.2), step(0.75, id)) * (0.75 + 0.25 * step(0.3, fract(y / 0.11)));
                    s.metal = 0.3;
                    s.rough = 0.5;
                } else {
                    // The dark inside, with goods on shelves.
                    let goods = noise(vec2f(along / 5., y / 5.) + id);
                    s.albedo = vec3f(0.05, 0.043, 0.036) + goods.xyz * vec3f(0.16, 0.10, 0.07) * step(0.35, fract(y / 0.55));
                    s.open = 0.35;
                    s.glow = vec3f(1., 0.72, 0.4) * (0.10 + goods.x * 0.35) * f.sun.w * 0.5;
                }
            }
        } else {
            let door = front && storey == 0. && floor(bay) == floor(bays * 0.5);
            let half_ = select(vec2f(0.62, 0.68), vec2f(0.5, 1.05), door);
            let middle = select(1.55, 1.05, door);
            let q = abs(vec2f(x, y - middle)) - half_;
            let d = max(q.x, q.y);
            let blind = !door && id > 0.86;
            if d < 0.1 && !blind {
                let framed = d > 0. || (!door && min(abs(abs(x) - 0.02), abs(y - middle - 0.25)) < 0.03) || d > -0.05;
                if framed || door {
                    s.albedo = select(wood * 1.4, vec3f(0.5, 0.49, 0.45), style == 0u && !door);
                    if style == 4u { s.albedo = vec3f(0.045, 0.035, 0.03); }
                    s.rough = 0.6;
                } else {
                    s.albedo = vec3f(0.02, 0.024, 0.027) + vec3f(0.10, 0.08, 0.06) * step(0.5, fract(id * 7.)) * step(abs(x), 0.5);
                    s.rough = 0.08;
                    s.normal = normalize(face + (dirt.xyz - 0.5) * 0.03);
                    s.glow = vec3f(1., 0.55, 0.22) * step(0.45, fract(id * 31.)) * f.sun.w * (0.45 + 0.5 * fract(id * 57.));
                }
                // The wall is thick, so the lintel throws a shadow.
                s.open *= mix(0.55, 1., smoothstep(0.02, 0.35, middle + half_.y - y));
            }
            // Sills and floors show on the outside.
            if style == 0u && abs(y) < 0.09 && storey > 0. { s.albedo = vec3f(0.42, 0.40, 0.37) * (0.7 + 0.5 * dirt.x); }
        }
    }
    if v.part == 1u { s.albedo = vec3f(0.36, 0.345, 0.32) * (0.6 + 0.6 * grit.b) * (0.75 + 0.5 * dirt.x); }
    if v.part == 1u && style == 4u { s.albedo = mix(paint, wood * 1.6, step(floors * STOREY + 0.3, v.at.y)); }
    if v.part == 1u && style != 4u { s.albedo = mix(s.albedo, paint * 0.9, step(floors * STOREY + 0.12, v.at.y) * step(face.y, 0.5)); }
    if v.part == 6u { s.albedo = vec3f(0.018); s.rough = 0.45; }
    if v.part == 5u {
        s.albedo = wood * 1.25;
        let post = abs(fract(select(v.at.x, v.at.z, abs(v.side.x) > 0.5) / 1.1) - 0.5);
        let up = fract((v.at.y - floors * STOREY) / STOREY);
        if style == 3u && abs(v.side.y) < 0.5 {
            // Carved arches between posts, dark behind.
            let hole = post < 0.4 && up > 0.42 && up < 0.86 - post * 0.5;
            if hole { s.albedo = vec3f(0.018, 0.014, 0.011); s.open = 0.3; s.glow = vec3f(1., 0.6, 0.28) * f.sun.w * 0.12; }
            else { s.albedo *= 0.75 + 0.5 * step(0.15, fract(up * 14.)); }
        } else if style != 3u {
            if abs(v.side.y) < 0.5 && (post < 0.44 && fract(select(v.at.x, v.at.z, abs(v.side.x) > 0.5) / 0.14) > 0.25) { discard; }
            s.albedo = paint * 0.6;
        }
    }
    // Walls face away from their own windows, and roofs lie above them.
    s.homely = 0.4;
    if v.part == 3u || v.part == 1u || v.part == 6u { s.homely = 0.12; }
    if v.part == 3u {
        if style == 3u && ((v.data.y >> 24u) & 15u) >= 8u {
            // Slates, each a little different.
            let r = floor(v.at.z / 0.34);
            let q = vec2f(floor(v.at.x / 0.42 + r * 0.5), r);
            s.albedo = tin(v.data) * 1.25 * (0.6 + 0.8 * hash21(q)) * mix(0.6, 1., smoothstep(0., 0.2, fract(v.at.z / 0.34)));
            s.rough = 0.65;
        } else {
            let rust = smoothstep(0.5, 0.75, noise(w.xz / 16.).x + 0.2 * grit.b);
            s.albedo = mix(tin(v.data), vec3f(0.20, 0.085, 0.035), rust * 0.65) * (0.8 + 0.3 * dirt.x);
            s.metal = 0.35 * (1. - rust);
            s.rough = mix(0.4, 0.85, rust);
            // Ridges run down the slope.
            let ridge = cos(v.at.x / 0.18 * 2. * PI) * (1. - smoothstep(25., 70., far));
            s.normal = normalize(face + turned(vec3f(ridge * 0.35, 0., 0.), v.yaw));
        }
        if v.side.y < 0. { s.albedo = wood; s.metal = 0.; s.open = 0.5; }
    }
    if v.part == 4u { s.albedo = wood * 1.2 * (0.8 + 0.3 * step(0.12, fract(v.at.z / 0.2))); }
    if f.ground.x > 0. { s = soaked(s, f.ground.x, 0.6); }
    let fresh = snowed(s.rel, s.normal);
    s.albedo = mix(s.albedo, vec3f(0.82, 0.86, 0.92), fresh);
    return finish(lit(s), v.rel);
}
