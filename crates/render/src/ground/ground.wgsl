struct Setup { far: vec4f, morph: vec4f, size: vec4f }
@group(1) @binding(0) var<uniform> g: Setup;
@group(1) @binding(1) var sheet_heights: texture_2d_array<f32>;
@group(1) @binding(2) var sheet_roads: texture_2d_array<f32>;
@group(1) @binding(3) var far_heights: texture_2d_array<f32>;
@group(1) @binding(4) var sheet_colour: texture_2d_array<f32>;
@group(1) @binding(5) var sheet_slope: texture_2d_array<f32>;
@group(1) @binding(6) var sheet_water: texture_2d_array<f32>;
@group(1) @binding(7) var sheet_ground: texture_2d_array<f32>;
@group(1) @binding(8) var sheet_kinds: texture_2d_array<f32>;
@group(1) @binding(9) var far_shape: texture_2d_array<f32>;
@group(1) @binding(10) var far_colour: texture_2d_array<f32>;
@group(1) @binding(11) var far_ground: texture_2d_array<f32>;
@group(1) @binding(12) var scans: texture_2d_array<f32>;

const TURF = 0;
const CRAGS = 1;
const CLIFF = 2;
const PEBBLES = 3;
const CELLS = 64;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    /// Place on the sheet, from 0 to 1.
    @location(1) on: vec2f,
    @location(2) @interpolate(flat) slots: vec2i,
    @location(3) @interpolate(flat) level: u32,
}

fn far_height(p: vec2i) -> f32 { return textureLoad(far_heights, clamp(p, vec2i(0), vec2i(g.size.xy) - 1), 0, 0).x; }

@vertex fn vertex(@builtin(vertex_index) index: u32, @location(0) corner: vec3f, @location(1) level: u32, @location(2) from_: vec4i) -> Out {
    let side = u32(CELLS + 3);
    let ring = vec2i(vec2u(index % side, index / side)) - 1;
    let k = clamp(ring, vec2i(0), vec2i(CELLS));
    let cell = corner.z / f32(CELLS);
    let rel = corner.xy + vec2f(k) * cell;
    let away = max(max(abs(rel.x), abs(rel.y)), g.morph.z) / (g.morph.w * corner.z);
    let morph = smoothstep(g.morph.x, g.morph.y, away);
    var h: vec2f;
    if from_.x >= 0 {
        h = textureLoad(sheet_heights, from_.zw + k, from_.x, 0).xy;
    } else {
        let stride = i32(cell * g.far.z);
        let at = from_.zw + k * stride;
        let odd = (k & vec2i(1)) * stride;
        // Corners in the middle of a coarser edge or diagonal lie on its line, as on the sheets.
        h = vec2f(far_height(at), 0.5 * (far_height(at + vec2i(odd.x, -odd.y)) + far_height(at - vec2i(odd.x, -odd.y))));
    }
    var y = mix(h.x, h.y, morph);
    if any(ring != k) { y -= cell * 1.5; }
    let p = vec3f(rel.x, y - f.eye.y, rel.y);
    return Out(f.clip_from_rel * vec4f(p, 1.), p, (vec2f(from_.zw + k)) / f32(CELLS * 2), from_.xy, level);
}

// ---- what the ground is made of ----

struct Look {
    colour: vec3f,
    snowy: f32,      // real metres above the sea
    normal: vec3f,
    open: f32,
    depth: f32,      // metres of water above the ground
    share: vec4f,    // rock, loose stones, bare earth, needles
    kind: vec4f,     // sand, rounded, fallen, muddy
}

fn upright(xz: vec2f) -> vec3f {
    let n = xz * 2. - 1.;
    return vec3f(n.x, sqrt(max(1. - dot(n, n), 0.0025)), n.y);
}
fn scan(p: vec2f, layer: i32) -> vec4f { return textureSample(scans, smooth_repeat, p, layer); }

struct Ground { albedo: vec3f, bump: vec2f, hollow: f32, rough: f32 }

/// Atlas's material: scans in several sizes and projections over the painted colour of the land, with strata on steep faces.
fn clad(look: Look, w: vec3f, far: f32) -> Ground {
    let a = w.xz / 4096.;
    let n = look.normal;
    let tilt = length(n.xz);
    // Whole numbers of repeats in 4096 m, for that is where places wrap.
    let broad = noise(a * 3. + vec2f(w.y, -w.y) / 2600.);
    let grit = noise(a * 21. + vec2f(w.y, w.y) / 640.);
    let warp = (broad.xy - 0.5) * 0.35;
    let level_ = vec2f(a.x, a.y);
    let crags = scan(level_ * 23. + warp, CRAGS);
    let chips = scan(vec2f(a.y, -a.x) * 152. + warp, CRAGS);
    let grass = mix(scan(level_ * 52., TURF), scan(level_ * 10. + warp, TURF), 0.3);
    let steep_x = scan(vec2f(a.y * 52. + w.y / 900., -w.y / 61. + a.x * 6.), CLIFF);
    let steep_z = scan(vec2f(a.x * 64. - w.y / 700., -w.y / 46. + a.y * 5.), CLIFF);
    let strata = mix(steep_z, steep_x, smoothstep(-0.27, 0.27, abs(n.x) - abs(n.z)));
    let mottling = (broad.x - 0.5) * 0.5 + (grit.x - 0.5) * 0.35;

    // Rock breaks through where the scans stand high, instead of fading in evenly.
    let rock = smoothstep(0.32, 0.68, look.share.x + (crags.b - 0.5) * 0.5 + mottling * 0.45 + smoothstep(0.35, 0.8, tilt) * 0.35);
    let loose = saturate1(look.share.y * 1.15 + (chips.b - 0.5) * 0.25 * step(0.02, look.share.y)) * (1. - rock);
    let faces = mix(crags, strata, 0.2 + 0.55 * saturate1(tilt * 1.5));
    let body = mix(grass, faces, max(rock, loose * 0.6));

    var out: Ground;
    var grain = 1. + (body.b - 0.5) * 0.95 + (chips.b - 0.5) * (0.25 + 0.35 * rock) + mottling * 0.42;
    out.bump = (body.rg - 0.5) * (0.7 + rock * 1.7) + (chips.rg - 0.5) * (0.25 + 0.6 * rock);
    out.hollow = mix(1., body.a, 0.6 + 0.3 * rock);
    out.rough = 0.92;
    let stone = mix(vec3f(0.2, 0.185, 0.17), vec3f(0.36, 0.33, 0.29), saturate1(broad.x * 0.7 + strata.b * 0.45));
    var colour = mix(look.colour, stone, rock * 0.55);
    // Patches of dry and of lush growth keep meadows from looking like felt.
    let green = saturate1(1. - rock - loose - look.share.z);
    colour *= mix(vec3f(1.), mix(vec3f(1.10, 1.02, 0.88), vec3f(0.84, 0.95, 0.86), smoothstep(0.3, 0.7, grit.y * 0.6 + broad.y * 0.4)), green * 0.7);

    // Close by, single stones, tufts and cracks.
    let close = 1. - smoothstep(70., 240., far);
    if close > 0. {
        let dx = dpdx(w.xz);
        let dy = dpdy(w.xz);
        let p = w.xz;
        let gravel = textureSampleGrad(scans, smooth_repeat, p / 2.0, PEBBLES, dx / 2.0, dy / 2.0);
        let blades = textureSampleGrad(scans, smooth_repeat, p / 4.0, TURF, dx / 4.0, dy / 4.0);
        let wall = select(vec2f(p.x, -w.y), vec2f(p.y, -w.y), abs(n.x) > abs(n.z));
        let wx = select(vec2f(dx.x, -dpdx(w.y)), vec2f(dx.y, -dpdx(w.y)), abs(n.x) > abs(n.z));
        let wy = select(vec2f(dy.x, -dpdy(w.y)), vec2f(dy.y, -dpdy(w.y)), abs(n.x) > abs(n.z));
        let cracks = textureSampleGrad(scans, smooth_repeat, wall / 8., CLIFF, wx / 8., wy / 8.);
        let stones = max(loose, look.share.z * 0.45);
        var fine = mix(blades, gravel, saturate1(stones * 1.4));
        fine = mix(fine, cracks, rock);
        let k = close * mix(0.75, 1., max(stones, rock)) * (1. - look.kind.x * loose * 0.6);
        grain *= mix(1., 0.42 + 1.16 * fine.b, k);
        out.bump += (fine.rg - 0.5) * k * (0.9 + 0.9 * stones + 0.5 * rock);
        out.hollow *= mix(1., fine.a, k * 0.7);
    }
    // Paint is purer than anything that grows.
    colour = mix(vec3f(luminance(colour)), colour, 0.80);
    out.albedo = colour * max(grain, 0.12);
    return out;
}

// A projected hillside needs its rock faces and broad colour variation long after
// individual blades and pebbles disappear. Keep the coordinates stable across
// tile boundaries and merge the two materials before applying snow and roads.
fn hillside(look: Look, w: vec3f, far: f32) -> Ground {
    let a = w.xz / 4096.;
    let broad = noise_at(a * 3. + vec2f(w.y, -w.y) / 2600., 1.).xy;
    let uv = a * 23. + (broad - 0.5) * 0.35;
    let lod = clamp(log2(max(far * f.gaze.w * 5.75, 1.)), 0., 9.);
    let crag = textureSampleLevel(scans, smooth_repeat, uv, CRAGS, lod);
    let tilt = length(look.normal.xz);
    let rock = smoothstep(0.32, 0.68, look.share.x + (crag.b - 0.5) * 0.5
        + (broad.x - 0.5) * 0.22 + smoothstep(0.35, 0.8, tilt) * 0.35);
    let stone = mix(vec3f(0.2, 0.185, 0.17), vec3f(0.36, 0.33, 0.29), broad.x);
    var colour = mix(look.colour, stone, rock * 0.55);
    colour *= 1. + (broad.x - 0.5) * 0.23 + (crag.b - 0.5) * (0.3 + rock);
    let relief = (crag.rg - 0.5) * (0.26 + rock * 1.05);
    return Ground(mix(vec3f(luminance(colour)), colour, 0.84), relief, mix(1., crag.a, 0.52), 0.92);
}
fn material(look: Look, w: vec3f, far: f32) -> Ground {
    let blend = smoothstep(145., 235., far / f.air.w);
    if blend >= 1. { return hillside(look, w, far); }
    let a = clad(look, w, far);
    if blend <= 0. { return a; }
    let b = hillside(look, w, far);
    return Ground(mix(a.albedo, b.albedo, blend), mix(a.bump, b.bump, blend),
                  mix(a.hollow, b.hollow, blend), a.rough);
}

/// Snow lies above its line, first on level ground and in hollows.
fn whitened(o: Ground, look: Look, w: vec3f) -> Ground {
    let ragged = noise(w.xz / 512.).x + noise(w.xz / 64.).y * 0.35 - 0.65;
    let cover = smoothstep(-90., 260., look.snowy - g.size.z + ragged * 620. - (1. - look.normal.y) * 1500.);
    var out = o;
    // Broken snow catches on ledges but leaves exposed bands of rock.
    let drift = smoothstep(0.38, 0.79, look.normal.y + ragged * 0.33);
    let snow = vec3f(0.76, 0.83, 0.91) * (0.83 + 0.17 * o.hollow + 0.14 * ragged);
    out.albedo = mix(o.albedo, snow, cover * drift);
    out.bump *= 1. - cover * 0.75;
    out.hollow = mix(o.hollow, 1., cover * 0.8);
    out.rough = mix(o.rough, 0.7, cover);
    return out;
}

/// The river: melt water, green-grey where it is deep and white where stones break it.
fn river(s: Surface, w: vec3f, depth: f32, far: f32) -> Surface {
    let t = f.eye.w;
    let calm = smoothstep(260., 900., far);
    let p = w.xz;
    let one = noise(p / 16. + vec2f(0.03, 0.09) * t);
    let two = noise(vec2f(p.y, -p.x) / 8. + vec2f(-0.08, 0.05) * t);
    let three = noise(p / 32. + vec2f(-0.02, 0.05) * t);
    let lean = (vec2f(one.y, two.y) + vec2f(two.w, one.w) * 0.5 - 0.75) * (1. - calm);
    let foam = smoothstep(0.62, 0.86, one.x * 0.45 + two.y * 0.35 + three.y * 0.35 + smoothstep(0.5, 0.05, depth) * 0.14) * (1. - calm * 0.6);
    var o = s;
    let murk = 1. - exp(-depth * 1.9);
    o.albedo = mix(s.albedo * 0.45, vec3f(0.085, 0.155, 0.145), murk);
    o.albedo = mix(o.albedo, vec3f(0.62, 0.68, 0.68), foam * 0.75);
    o.face = vec3f(0., 1., 0.);
    o.normal = normalize(vec3f(lean.x * 0.55, 1., lean.y * 0.55));
    o.rough = mix(0.09 + calm * 0.2, 0.6, foam);
    o.open = 1.;
    return o;
}

fn painted(o: Ground, look: Look, rel: vec3f) -> Surface {
    var s = surface(rel, look.normal, o.albedo, o.rough);
    s.normal = normalize(look.normal + vec3f(o.bump.x, 0., o.bump.y));
    s.open = look.open * o.hollow;
    return s;
}
fn weathered(s: Surface) -> Surface {
    var o = s;
    if f.ground.x > 0. { o = soaked(o, f.ground.x, 0.85); }
    let fresh = snowed(o.rel, o.normal);
    o.albedo = mix(o.albedo, vec3f(0.82, 0.86, 0.92), fresh * 0.56);
    return o;
}

// Beyond the local shadow cascades rough soil receives skylight and
// mountain shadow. Retain the full reflective path for water and wet roads.
fn sunlight_on_land(s: Surface, far: f32) -> vec3f {
    if s.rough < 0.6 || far < 250. { return lit(s); }
    let hill = hills(s.rel);
    let direct = max(dot(s.normal, f.caster.xyz), 0.) * hill.x * (1. - f.below.w);
    let open = s.open * hill.y * mix(1., 0.13, f.below.w);
    let sky = mix(f.below.rgb, f.above.rgb, s.normal.y * 0.5 + 0.5);
    let diffuse = s.albedo * (sky * open + f.sunlight.rgb * direct) + sky * (0.024 * open);
    if far > 345. { return diffuse; }
    return mix(lit(s), diffuse, smoothstep(250., 345., far));
}

/// Atlas's ways to study the ground: bare relief, levels of detail, and the mesh itself.
fn study(v: Out, n: vec3f, albedo: vec3f) -> vec4f {
    let y = saturate1((v.rel.y + f.eye.y) / 1170.);
    let light = 0.35 + 0.9 * max(dot(n, normalize(vec3f(-0.55, 0.75, -0.35))), 0.);
    var c = mix(vec3f(0.035, 0.11, 0.10), vec3f(0.60, 0.48, 0.32), y * y + y * 0.25);
    if g.size.w > 1.5 && g.size.w < 2.5 {
        let hue = fract(f32(v.level) * 0.381966 + 0.08) * 6.;
        c = mix(vec3f(0.3), saturate(vec3f(abs(hue - 3.) - 1., 2. - abs(hue - 2.), 2. - abs(hue - 4.))), 0.75) * 0.5;
    }
    if g.size.w > 2.5 {
        // Corners of the mesh lie on whole numbers, and its diagonals where their sum is whole.
        let at = v.on * f32(CELLS * 2);
        let p = vec3f(at, at.x + at.y);
        let wide = fwidth(p);
        let near = abs(fract(p + 0.5) - 0.5) / max(wide, vec3f(1e-6));
        let seen = 1. - smoothstep(vec3f(0.25), vec3f(0.6), wide);
        let edge = (1. - smoothstep(vec3f(0.4), vec3f(1.3), near)) * seen;
        c = mix(albedo * 0.35, vec3f(0.14, 0.62, 0.48), max(edge.x, max(edge.y, edge.z)));
    }
    return vec4f(exposed(c * light * 1.9), 1.);
}

@fragment fn far_fragment(v: Out) -> @location(0) vec4f {
    let at = ((v.rel.xz - g.far.xy) * g.far.z + 0.5) / g.size.xy;
    let half_ = vec2f(textureDimensions(far_colour));
    let on = ((v.rel.xz - g.far.xy) * g.far.z * 0.5 + 0.5) / half_;
    let shape = textureSample(far_shape, smooth_clamp, at, 0);
    let c = textureSample(far_colour, smooth_clamp, on, 0);
    let look = Look(c.rgb, 1500. + 4000. * c.a, upright(shape.xy), shape.z, 0., textureSample(far_ground, smooth_clamp, on, 0), vec4f(0.));
    let w = wrapped(v.rel);
    let far = length(v.rel);
    var s = weathered(painted(whitened(hillside(look, w, far), look, w), look, v.rel));
    // The last survey runs on to the horizon, which only looks like land from low down.
    if f.eye.y > 6000. && any(abs(at - 0.5) > vec2f(0.5)) { discard; }
    let wet = smoothstep(0.45, 0.75, shape.w);
    if wet > 0. {
        let r = river(s, w, 1.5, far);
        s.albedo = mix(s.albedo, r.albedo, wet);
        s.normal = normalize(mix(s.normal, r.normal, wet));
        s.rough = mix(s.rough, r.rough, wet);
    }
    if g.size.w > 0.5 { return study(v, look.normal, s.albedo); }
    return finish(sunlight_on_land(s, far), v.rel);
}

// ---- roads ----

/// Metres left of the middle, metres along, metres outside the paved edge, and kind.
fn road_at(on: vec2f, slot: i32) -> vec4f {
    let at = on * 256.;
    let p = min(vec2i(at), vec2i(255));
    let t = at - vec2f(p);
    let a = textureLoad(sheet_roads, p, slot, 0);
    let b = textureLoad(sheet_roads, p + vec2i(1, 0), slot, 0);
    let c = textureLoad(sheet_roads, p + vec2i(0, 1), slot, 0);
    let d = textureLoad(sheet_roads, p + vec2i(1, 1), slot, 0);
    let nearest = select(select(a, b, t.x > 0.5), select(c, d, t.x > 0.5), t.y > 0.5);
    // Values of two roads must not be blended, nor places along both ends of a stretch of 36 m.
    if any(vec3f(b.w, c.w, d.w) != vec3f(a.w)) { return nearest; }
    var out = mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
    if any(abs(vec3f(b.y, c.y, d.y) - a.y) > vec3f(8.)) { out.y = nearest.y; }
    return out;
}
/// A painted line, as wide as `half_` to each side, that never gets thinner than a pixel without getting fainter.
fn line(d: f32, half_: f32, pixel: f32) -> f32 {
    let w = max(half_, pixel * 0.5);
    return smoothstep(w + pixel * 0.5, w - pixel * 0.5, abs(d)) * half_ / w;
}

fn roadway(s: Surface, r: vec4f, w: vec3f, far: f32, pixel: f32) -> Surface {
    let code = u32(r.w + 0.5);
    let kind = code & 7u;
    let bare = (code & 8u) != 0u;
    let n = noise(w.xz / 32.);
    let m = noise(w.xz / 8.);
    let grain = noise(w.xz / 1.);
    var o = s;
    // Traffic has pressed the edges of the verge flat, and dust lies there.
    let verge = smoothstep(1.7, 0.1, r.z + (m.y - 0.5) * 1.2);
    let dust = vec3f(0.225, 0.19, 0.145) * (0.72 + 0.56 * grain.w) * (0.85 + 0.3 * n.x);
    o.albedo = mix(o.albedo, dust, verge * 0.6);
    o.normal = normalize(mix(o.normal, o.face, verge * 0.45));
    if kind > 3u {
        // Ruts on an unsealed road.
        let rut = line(abs(r.x) - 0.8, 0.28, max(pixel, 0.15));
        let inside = smoothstep(0.3, -0.35, r.z + (m.x - 0.5) * 0.7);
        o.albedo = mix(o.albedo, dust * (1. - 0.28 * rut), inside * 0.8);
        return o;
    }
    let ragged = (m.y - 0.5) * 0.34 + (grain.y - 0.5) * 0.1;
    let soft = max(pixel, 0.02);
    let paved = smoothstep(soft, -soft, r.z + ragged + 0.05);
    if paved <= 0. { return o; }
    // Tarmac: bleached by the sun, polished and darkened where wheels run, patched here and there.
    let lane = select(1.95, 1.55, kind == 3u);
    let wheel = exp(-square((abs(abs(r.x) - lane) - 0.8) / 0.34));
    let patch_ = smoothstep(0.71, 0.73, noise(w.xz / 64. + 0.37).z) * f32(kind == 3u);
    var tar = vec3f(0.105, 0.102, 0.098) * (0.82 + 0.36 * n.x) * (0.8 + 0.4 * grain.w) * (0.9 + 0.2 * m.y);
    tar *= 1. - 0.16 * wheel - 0.34 * patch_;
    let crack = smoothstep(0.035, 0., abs(noise(w.xz / 16. + 0.11).y - 0.5)) * smoothstep(0.5, 0.68, n.y) * (1. - smoothstep(25., 70., far));
    tar *= 1. - 0.5 * crack;
    // Dust blown in from the edges.
    tar = mix(tar, dust * 0.85, 0.5 * smoothstep(-0.75, 0.05, r.z + (n.y - 0.5) * 0.8) + 0.06);
    if !bare {
        let wear = smoothstep(0.18, 0.5, m.x * 0.6 + grain.x * 0.4 + select(0.1, -0.02, kind == 3u));
        var white = line(r.z + 0.24, 0.055, pixel) * f32(kind < 3u);
        var yellow = 0.;
        let dash = smoothstep(0.02, -0.02, abs(fract(r.y / 9.) - 0.5) - 0.17);
        if kind == 2u { white = max(white, line(r.x, 0.055, pixel) * dash); }
        if kind == 3u { white = max(white, line(r.x, 0.045, pixel) * dash * 0.75); }
        if kind == 1u { white = max(white, line(abs(r.x) - 5.05, 0.055, pixel) * dash); yellow = line(abs(r.x) - 1.55, 0.055, pixel); }
        if kind == 0u { white = max(white, max(line(abs(r.x) - 6.65, 0.06, pixel), line(abs(r.x) - 10.15, 0.06, pixel)) * dash); yellow = line(abs(r.x) - 2.8, 0.06, pixel); }
        tar = mix(tar, vec3f(0.56, 0.55, 0.52), white * wear * 0.85);
        tar = mix(tar, vec3f(0.52, 0.36, 0.09), yellow * wear * 0.85);
    }
    o.albedo = mix(o.albedo, tar, paved);
    let flat_ = normalize(s.face + vec3f(grain.x - 0.5, 0., grain.y - 0.5) * 0.12 * (1. - smoothstep(8., 40., far)));
    o.normal = normalize(mix(o.normal, flat_, paved));
    o.rough = mix(o.rough, 0.82 - 0.14 * wheel, paved);
    o.open = mix(o.open, 1., paved * 0.8);
    return o;
}

@fragment fn near_fragment(v: Out) -> @location(0) vec4f {
    // First and last texels lie exactly on the edges.
    let fine = (v.on * 256. + 0.5) / 257.;
    let coarse = (v.on * 128. + 0.5) / 129.;
    let slot = v.slots.x;
    let c = textureSample(sheet_colour, smooth_clamp, fine, slot);
    let slope = textureSample(sheet_slope, smooth_clamp, fine, slot);
    let depth = (textureSample(sheet_water, smooth_clamp, fine, slot).x * 255. - 100.) / 80.;
    let look = Look(c.rgb, 1500. + 4000. * c.a, upright(slope.xy), slope.z, depth,
        textureSample(sheet_ground, smooth_clamp, coarse, slot), textureSample(sheet_kinds, smooth_clamp, coarse, slot));
    let w = wrapped(v.rel);
    let far = length(v.rel);
    let pixel = max(length(dpdx(v.rel)), length(dpdy(v.rel)));
    var road = vec4f(0., 0., 3., 0.);
    if v.slots.y >= 0 { road = road_at(v.on, v.slots.y); }
    // The edge jitter plus offset in roadway is at most 0.27 m. Inside
    // that margin the asphalt replaces the entire ground material.
    let sealed = (u32(road.w + 0.5) & 7u) <= 3u;
    var s = surface(v.rel, look.normal, look.colour, 0.92);
    s.open = look.open;
    if !sealed || road.z > -0.27 - max(pixel, 0.02) {
        s = painted(whitened(material(look, w, far), look, w), look, v.rel);
        s.albedo *= 1. - 0.45 * smoothstep(-0.35, 0., depth);
    }
    if road.z < 2.5 { s = roadway(s, road, w, far, pixel); }
    s = weathered(s);
    if depth > 0. {
        let r = river(s, w, depth, far);
        let k = smoothstep(0., 0.12, depth);
        s.albedo = mix(s.albedo, r.albedo, k);
        s.normal = normalize(mix(s.normal, r.normal, k));
        s.face = r.face;
        s.rough = mix(s.rough, r.rough, k);
        s.open = mix(s.open, r.open, k);
    }
    if g.size.w > 0.5 { return study(v, look.normal, s.albedo); }
    return finish(sunlight_on_land(s, far), v.rel);
}
