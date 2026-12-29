struct Card { page: f32, across: f32, radius: f32, low: f32, high: f32, aspect: f32, conifer: f32, b: f32 }
@group(1) @binding(0) var leaf_colour: texture_2d_array<f32>;
@group(1) @binding(1) var leaf_lean: texture_2d_array<f32>;
@group(1) @binding(2) var leaf_light: texture_2d_array<f32>;
@group(1) @binding(3) var card_colour: texture_2d_array<f32>;
@group(1) @binding(4) var card_lean: texture_2d_array<f32>;
@group(1) @binding(5) var card_light: texture_2d_array<f32>;
@group(1) @binding(6) var<storage, read> cards: array<Card>;

@group(1) @binding(7) var crowns: texture_2d_array<f32>;

// Snow settles on upper branches. Use the same snow line as the ground,
// including the persistent high altitude snow between winter storms.
fn frost(rel: vec3f) -> f32 {
    return smoothstep(f.ground.z - 32., f.ground.z + 42., f.eye.y + rel.y);
}
fn frosted(s: Surface, layer: f32) -> Surface {
    var out = s;
    out.albedo = mix(s.albedo, vec3f(0.52, 0.62, 0.75), layer);
    out.through *= 1. - layer;
    out.normal = normalize(s.normal + vec3f(0., 0.55 * layer, 0.));
    return out;
}

struct Leaf {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tint: vec4f,
    /// How much light comes through, height on the plant, luck of the plant.
    @location(4) more: vec3f,
    @location(5) @interpolate(flat) layer: u32,
    @location(6) @interpolate(flat) fade: f32,
}
fn turned(p: vec3f, yaw: f32) -> vec3f {
    let s = sin(yaw);
    let c = cos(yaw);
    return vec3f(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
}
/// Crowns lean with the wind and their leaves tremble.
fn blown(rel: vec3f, foot: vec3f, height: f32, luck: f32, sway: f32, flutter: f32, beat: f32) -> vec3f {
    let wind = 0.12 + f.glow.w;
    let at = foot.xz + f.eye.xz;
    let t = f.eye.w;
    let gust = 0.55 + 0.45 * sin(t * 0.55 + dot(at, vec2f(0.021, 0.013)));
    let lean = (sin(t * 1.25 + luck * 40. + dot(at, vec2f(0.05, 0.03))) * 0.35 + 0.65) * gust * wind * sway * sway * height * 0.02;
    let tremble = sin(t * 6.5 + beat * 44. + luck * 90.) * flutter * wind * 0.055;
    return rel + vec3f(lean + tremble, tremble * 0.6, lean * 0.4 - tremble * 0.7);
}
@vertex fn leaf_vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Leaf {
    let d = drawn(i);
    let half_ = bitcast<f32>(d.it.a);
    let yaw = bitcast<f32>(d.it.b);
    let luck = bitcast<f32>(d.it.c);
    let size = vec3f(half_, d.it.scale, half_);
    let m = unpack4x8unorm(material);
    let rel = blown(d.rel + turned(p * size, yaw), d.rel, d.it.scale, luck, m.y, m.z, m.w);
    return Leaf(f.clip_from_rel * vec4f(rel, 1.), rel, turned(normalize(n.xyz / size), yaw), uv, tint, vec3f(max(n.w, 0.), p.y, luck), material & 255u, d.fade);
}
/// A direction, or another one where there is none, as on twigs that are seen from their very edge.
fn unit(v: vec3f, other: vec3f) -> vec3f {
    let k = dot(v, v);
    if k > 1e-20 { return v * inverseSqrt(k); }
    return other;
}
fn linear(c: vec3f) -> vec3f { return pow(c, vec3f(2.2)); }
/// No two trees have quite the same green.
fn varied(c: vec3f, luck: f32) -> vec3f {
    let a = fract(luck * 17.3) - 0.5;
    let b = fract(luck * 71.9) - 0.5;
    return c * (1. + vec3f(0.26, 0.10, -0.12) * a) * (1. + 0.34 * b);
}
fn cover(a: f32) -> f32 { return saturate1((a - 0.5) / max(fwidth(a), 0.02) + 0.5); }

@fragment fn leaf_fragment(v: Leaf, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let texel = textureSample(leaf_colour, smooth_repeat, v.uv, v.layer);
    let alpha = cover(texel.a);
    if alpha <= 0. || faded(v.fade, v.clip.xy) { discard; }
    let lean = textureSample(leaf_lean, smooth_repeat, v.uv, v.layer).xy - 0.502;
    let light = textureSample(leaf_light, smooth_repeat, v.uv, v.layer).xy;
    var n = unit(v.normal, vec3f(0., 1., 0.));
    let flat_ = unit(cross(dpdy(v.rel), dpdx(v.rel)), n);
    // The picture's own relief, along the directions in which it lies on the leaf.
    let dx = dpdx(v.rel); let dy = dpdy(v.rel);
    let ux = dpdx(v.uv); let uy = dpdy(v.uv);
    let t = unit(dx * uy.y - dy * ux.y, vec3f(0.)) * select(1., -1., ux.x * uy.y - ux.y * uy.x < 0.);
    let b = unit(dy * ux.x - dx * uy.x, vec3f(0.)) * select(1., -1., ux.x * uy.y - ux.y * uy.x < 0.);
    n = unit(n + (t * lean.x + b * lean.y) * 1.3, n);
    var s = surface(v.rel, n, varied(texel.rgb * linear(v.tint.rgb), v.more.z), 0.72);
    // Shadows are looked up a little toward the light, out of the leaf's own card.
    s.face = select(-flat_, flat_, dot(flat_, f.caster.xyz) > 0.);
    s.through = v.more.x * light.x;
    s.open = v.tint.a * light.y;
    let cover_ = smoothstep(-0.18, 0.47, n.y + 0.28 * (light.y - 0.55));
    s = frosted(s, frost(v.rel) * cover_ * smoothstep(0.08, 0.35, v.more.y));
    if f.ground.x > 0. { s = soaked(s, f.ground.x, 0.4); }
    return vec4f(finish(lit(s), v.rel).rgb, alpha);
}
@fragment fn leaf_shadow(v: Leaf) { if textureSample(leaf_colour, smooth_repeat, v.uv, v.layer).a < 0.45 { discard; } }

struct Far {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) page: i32,
    @location(3) @interpolate(flat) fade: f32,
    @location(4) @interpolate(flat) right: vec3f,
    @location(5) @interpolate(flat) up: vec3f,
    @location(6) @interpolate(flat) luck: f32,
    // Offset and page of the next azimuth, plus horizontal and vertical blends.
    @location(7) @interpolate(flat) views: vec4f,
}
fn card(i: u32, p: vec2f, sunward: bool, distant: bool) -> Far {
    let d = drawn(i);
    let c = cards[d.it.what & 0xfffu];
    let half_ = bitcast<f32>(d.it.a);
    let yaw = bitcast<f32>(d.it.b);
    let height = d.it.scale;
    let wide = half_ / c.aspect;
    let middle = d.rel + vec3f(0., (c.low + c.high) * 0.5 * height, 0.);
    let back = select(normalize(-middle), f.caster.xyz, sunward);
    let luck = bitcast<f32>(d.it.c);
    // The near field uses the actual tree baked from this shape. Generic
    // silhouettes appear only in the distant woods through the field fade.
    if distant && c.conifer > 0. && back.y < 0.61 + 0.23 * luck {
        let right = normalize(vec3f(back.z, 0., -back.x));
        let rel = d.rel + right * (p.x * height * 0.29) + vec3f(0., (p.y * 0.52 + 0.48) * height, 0.);
        let uv = vec2f((min(3., floor(luck * 4.)) + p.x * 0.5 + 0.5) * 0.25, 0.5 - p.y * 0.5);
        // Values common to an entire crown need only be evaluated at its corners.
        let lighting = vec3f(dot(right, f.caster.xyz), dot(back, f.caster.xyz), frost(middle));
        return Far(f.clip_from_rel * vec4f(rel, 1.), rel, uv, -1, d.fade, lighting, vec3f(0.), luck, vec4f(0.));
    }
    let rise = clamp(asin(clamp(back.y, -1., 1.)), 0., 1.2);
    let turn = (atan2(back.x, back.z) - yaw) / (PI * 0.25) + 16.;
    var row = select(select(0., 1., rise > 0.25), 2., rise > 0.78);
    var pictured = array<f32, 3>(0., 0.5, 1.05)[u32(row)];
    var side = u32(floor(turn + 0.5)) % 8u;
    var views = vec4f(0.);
    if !distant && !sunward {
        // Crossing a 45-degree boundary used to replace the entire canopy.
        // Blend adjacent views, including across the wrap and texture pages.
        side = u32(floor(turn)) % 8u;
        let next = (side + 1u) % 8u;
        let across = u32(c.across);
        let shift = (f32(next % across) - f32(side % across)) / c.across;
        row = select(0., 1., rise > 0.5);
        let vertical = select(smoothstep(0.15, 0.35, rise), smoothstep(0.65, 0.90, rise), row > 0.);
        pictured = mix(row * 0.5, select(0.5, 1.05, row > 0.), vertical);
        views = vec4f(shift, c.page + f32(next / across), smoothstep(0.24, 0.76, fract(turn)), vertical);
    }
    let level = max(length(back.xz), 1e-3);
    let right = vec3f(back.z / level, 0., -back.x / level);
    let up = cross(back, right);
    let tall = (c.high - c.low) * 0.5 * cos(pictured) + c.radius * sin(pictured);
    let rel = middle + right * p.x * c.radius * wide + up * p.y * tall * height;
    let uv = vec2f((f32(side % u32(c.across)) + p.x * 0.499 + 0.5) / c.across, (row + 0.5 - p.y * 0.499) / 3.);
    return Far(f.clip_from_rel * vec4f(rel, 1.), rel, uv, i32(c.page) + i32(side / u32(c.across)), d.fade, right, up, luck, views);
}
@vertex fn card_vertex(@location(0) p: vec3f, @builtin(instance_index) i: u32) -> Far {
    return card(i, p.xy, false, false);
}
@vertex fn woodland_vertex(@location(0) p: vec3f, @builtin(instance_index) i: u32) -> Far {
    var tree = card(i, p.xy, false, true);
    if tree.page < 0 { tree.up = hills(drawn(i).rel); }
    return tree;
}
@vertex fn card_shadow_vertex(@location(0) p: vec3f, @builtin(instance_index) i: u32) -> Far { return card(i, p.xy, true, false); }

// Atlas crown relief, lit in linear HDR alongside the drivable world.
fn pine(v: Far) -> vec4f {
    let packed = textureSample(crowns, smooth_clamp, v.uv, 0);
    let alpha = cover(packed.a + 0.13);
    if alpha <= 0. || faded(v.fade, v.clip.xy) { discard; }
    let branch = packed.rgb / max(0.37, packed.a);
    let x = fract(v.uv.x * 4.) * 2. - 1.;
    let side = clamp(x * 1.24 + 0.42 * (branch.g - 0.5), -1., 1.);
    let key = v.right;
    let diffuse = max(0., 0.38 * f.caster.y + side * key.x + key.y * 0.56);
    let rim = pow(max(0., -key.y), 4.) * abs(side);
    let snow = smoothstep(0.54, 0.97, branch.b + key.z * 0.32) * key.z * (0.68 + 0.21 * v.luck);
    let needles = mix(vec3f(0.048, 0.105, 0.073), vec3f(0.106, 0.155, 0.062), v.luck * v.luck);
    let base = mix(needles, vec3f(0.66, 0.74, 0.84), snow);
    let shade = (0.27 + branch.r * 1.04) * (1.31 - 0.67 * v.uv.y);
    var sun = v.up.x;
    if length(v.rel) < 260. { sun *= sun_near(v.rel, f.caster.xyz); }
    let light = skylight(1., v.up.y) + homelight(v.up.z) * 0.6 + f.sunlight.rgb * sun * (diffuse + rim * 0.6 + 0.09);
    return vec4f(finish(base * shade * light, v.rel).rgb, alpha);
}

fn shade_card(v: Far, uv: vec2f, page: i32) -> vec4f {
    // Derivatives belong to the continuous quad, never to the jump between
    // atlas cells. Each pixel still takes just one set of texture samples.
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    let texel = textureSampleGrad(card_colour, smooth_clamp, uv, page, dx, dy);
    let alpha = cover(texel.a);
    if alpha <= 0. || faded(v.fade, v.clip.xy) { discard; }
    // The baker stores the second component pointing down the image.
    let lean = (textureSampleGrad(card_lean, smooth_clamp, uv, page, dx, dy).xy - 0.502) * 2.;
    let light = textureSampleGrad(card_light, smooth_clamp, uv, page, dx, dy).xy;
    let back = cross(v.right, v.up);
    let n = normalize(v.right * lean.x - v.up * lean.y + back * sqrt(max(1. - dot(lean, lean), 0.02)));
    var s = surface(v.rel, n, varied(texel.rgb, v.luck), 0.8);
    s.face = f.caster.xyz;
    s.through = light.x * 0.8;
    s.open = light.y;
    s = frosted(s, frost(v.rel) * smoothstep(-0.23, 0.42, n.y + 0.42 * (light.y - 0.5)));
    if f.ground.x > 0. { s = soaked(s, f.ground.x, 0.4); }
    return vec4f(finish(lit(s), v.rel).rgb, alpha);
}
@fragment fn card_fragment(v: Far) -> @location(0) vec4f {
    let right = dither(v.clip.yx) < v.views.z;
    let above = dither(vec2f(v.clip.x, -v.clip.y)) < v.views.w;
    let uv = v.uv + vec2f(select(0., v.views.x, right), select(0., 1. / 3., above));
    return shade_card(v, uv, select(v.page, i32(v.views.y), right));
}
@fragment fn woodland_fragment(v: Far) -> @location(0) vec4f {
    if v.page < 0 { return pine(v); }
    return shade_card(v, v.uv, v.page);
}
@fragment fn card_shadow(v: Far) {
    if textureSample(card_colour, smooth_clamp, v.uv, v.page).a < 0.45 { discard; }
}
