struct Setup { far: vec4f, morph: vec4f, size: vec4f, tracks: vec4f }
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

@group(1) @binding(13) var prints: texture_2d_array<f32>;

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

// Vary the existing vegetation pigment, leaving bare ground, orchards in
// snow, and the dry side of the pass to their own materials.
fn meadow(tint: vec3f, broad: vec2f, fine: vec2f, n: vec3f) -> vec3f {
    let alive = smoothstep(0.012, 0.064, tint.g - tint.b) * smoothstep(-0.04, 0.03, tint.g - tint.r);
    let damp = smoothstep(0.31, 0.70, broad.y * 0.46 + fine.x * 0.54 + n.z * 0.12);
    let drying = smoothstep(0.46, 0.69, fine.y * 0.66 + broad.x * 0.34);
    let leaf = mix(vec3f(0.58, 0.74, 0.53), vec3f(1.20, 1.05, 0.72), drying);
    let grass = mix(leaf, vec3f(0.23, 0.41, 0.39), damp);
    return tint * mix(vec3f(1.), grass, alive);
}

// The same lithology on both sides of the transition to the hillside shader.
fn slate(broad: f32, grain: f32) -> vec3f {
    return mix(vec3f(0.058, 0.071, 0.086), vec3f(0.28, 0.231, 0.175),
               smoothstep(0.20, 0.78, broad * 0.66 + grain * 0.34));
}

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
    let cliff = max(rock, smoothstep(0.45, 0.73, tilt));
    var colour = meadow(look.colour, broad.xy, grit.xy, n);
    colour = mix(colour, slate(broad.x, grit.y), cliff * 0.71);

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
    // A second projection follows the vertical face. Integer horizontal
    // repeats keep the mineral seams fixed when the camera origin wraps.
    let grain = noise_at(a * 21. + vec2f(w.y, w.y) / 640., max(0., lod - 1.)).xy;
    let wall_uv = vec2f(a.x * 19. + a.y * 26. + w.y / 270.,
                         -w.y / 91. + a.x * 14. - a.y * 17.) + (broad.yx - 0.5) * 0.35 + (grain - 0.5) * 0.09;
    let seam = textureSampleLevel(scans, smooth_repeat, wall_uv, CLIFF, lod + 0.4);
    let cliff = max(rock, smoothstep(0.45, 0.73, tilt));
    let face = mix(crag, seam, cliff * 0.46);
    var colour = mix(meadow(look.colour, broad, grain, look.normal), slate(broad.x, grain.y), cliff * 0.71);
    let fracture = (face.b - 0.5) * (0.70 + cliff * 2.15) + (grain.x - 0.5) * 0.55;
    colour *= max(0.23, 0.92 + (broad.x - 0.5) * 0.46 + fracture);
    let relief = (face.rg - 0.5) * (0.37 + cliff * 2.25);
    return Ground(mix(vec3f(luminance(colour)), colour, 0.87), relief, mix(1., face.a, 0.80), 0.92);
}
fn material(look: Look, w: vec3f, far: f32) -> Ground {
    let blend = smoothstep(130., 275., far / f.air.w);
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
    // The survey already accounts for aspect, desert climate and slope.
    // Restore wind-packed snow on high crests where the valley is dry.
    // world::REAL_HEIGHT converts map elevations to survey metres.
    let crest = w.y * 5. - max(4670., g.size.z + 790.);
    let height = max(look.snowy - g.size.z, crest * 0.78);
    let ledge = look.normal.y + (o.hollow - 0.87) * 0.42 + o.bump.y * 0.18;
    let cover = smoothstep(-100., 185., height + ragged * 800. - (1. - ledge) * 950.);
    var out = o;
    // Broken snow catches on ledges but leaves exposed bands of rock.
    let drift = smoothstep(0.42, 0.87, ledge + ragged * 0.58);
    let snowpack = cover * drift;
    let snow = vec3f(0.79, 0.865, 0.98) * (0.83 + 0.17 * o.hollow + 0.14 * ragged);
    out.albedo = mix(o.albedo, snow, snowpack);
    out.bump *= 1. - snowpack * 0.75;
    out.hollow = mix(o.hollow, 1., snowpack * 0.8);
    out.rough = mix(o.rough, 0.7, snowpack);
    return out;
}

// Two overlapping strokes carry ripples downhill. Each fades out before
// wrapping, so bends cannot stretch the pattern indefinitely.
fn river(s: Surface, w: vec3f, depth: f32, far: f32, current: vec2f, pixel: f32) -> Surface {
    let near = 1. - smoothstep(170., 680., far);
    let deep = smoothstep(0.05, 1.85, depth);
    var o = s;
    o.face = vec3f(0., 1., 0.);
    o.normal = o.face;
    o.open = 1.;
    o.rough = 0.29;
    let pool = vec3f(0.012, 0.050, 0.069);
    o.albedo = mix(vec3f(0.060, 0.137, 0.134), pool, deep);
    // Broad gravel bars and broken water remain legible from a bridge
    // after the animated ripples have faded. Sample in world space.
    let bar = noise_at(w.xz / 64., log2(max(1., far * f.gaze.w * 8.)));
    let shallows = smoothstep(0.58, 0.78, bar.x + 0.28 * (bar.y - 0.5));
    let lip = 1. - smoothstep(0.12, 0.95, depth);
    let froth = smoothstep(0.46, 0.78, bar.z + bar.y * 0.19) * (lip * 0.18 + shallows * 0.055);
    o.albedo = mix(o.albedo * (0.58 + bar.x * 0.8) + vec3f(0.011, 0.039, 0.036) * shallows,
                   vec3f(0.49, 0.63, 0.62), froth);
    if near <= 0. { return o; }

    let t = f.eye.w;
    let p = w.xz;

    let flow = current / max(1., length(current));
    let rush = smoothstep(0.04, 0.88, length(flow));
    let speed = flow * (1.1 + bar.x * 1.45);
    let phase = fract(t * 0.25 + bar.x * 0.32);
    let offset = fract(phase + 0.5);
    let q = p + bar.yz * 0.38;
    let lod = max(0., log2(max(1., pixel * 32.)));
    let a = noise_at((q - speed * ((phase - 0.5) * 4.)) / 16., lod);
    let b = noise_at((q - speed * ((offset - 0.5) * 4.)) / 16., lod);
    let swell = mix(a, b, abs(phase * 2. - 1.));
    // Small wind ripples persist on lakes and flat reaches.
    let grain = noise_at(p / 4. + vec2f(0.0625, -0.03125) * t + swell.xy * 0.08, lod + 2.);
    let shoal = (1. - smoothstep(0.15, 1.15, depth)) * (0.15 + bar.y);
    let broken = smoothstep(0.54, 0.74, bar.x * 0.62 + bar.y * 0.38);
    let riffle = rush * saturate1(shoal + broken);
    let crest = swell.y * 0.55 + swell.x * 0.28 + grain.y * 0.17;
    // Keep individual white caps in the faster runs. Smooth away the
    // smallest ones at grazing angles before they turn into bright specks.
    let foam = smoothstep(0.58, 0.745, crest + riffle * 0.086) * riffle
        * (1. - 0.66 * smoothstep(0.2, 1.4, pixel));
    let lean = (swell.xy - 0.5) * (0.12 + 0.28 * rush + riffle * 0.32) + (grain.xy - 0.5) * 0.16;
    o.normal = normalize(vec3f(lean.x * near, 1., lean.y * near));
    o.rough = mix(o.rough, 0.17 + 0.08 * riffle + 0.32 * foam, near);
    let bed = mix(s.albedo * vec3f(0.46, 0.75, 0.68), o.albedo, smoothstep(0., 0.7, depth));
    let body = bed * (0.62 + 0.5 * bar.x + 0.25 * swell.x) + vec3f(0.012, 0.026, 0.024) * riffle;
    o.albedo = mix(o.albedo, mix(body, vec3f(0.65, 0.77, 0.75), foam), near);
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
    let direct = max(dot(s.normal, f.caster.xyz), 0.) * hill.x;
    let sky = (skylight(s.normal.y, hill.y) + homelight(hill.z)) * s.open;
    let diffuse = s.albedo * (sky + f.sunlight.rgb * direct) + sky * 0.024;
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
    outdoors = true;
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
    if shape.w > 0.001 {
        let shore = noise_at(w.xz / 128., log2(max(1., far * f.gaze.w * 4.)));
        let water = shape.w + (shore.x - 0.5) * 0.13 * smoothstep(0., 0.3, shape.w);
        let wet = smoothstep(0.28, 0.67, water);
        let stones = smoothstep(0.04, 0.31, water);
        s.albedo = mix(s.albedo, vec3f(0.27, 0.258, 0.23) * (0.4 + 1.2 * shore.y), stones);
        if wet > 0. {
            let r = river(s, w, 0.38 + 1.5 * smoothstep(0.41, 0.75, water), far, vec2f(0.), 1.);
            s.albedo = mix(s.albedo, r.albedo, wet);
            s.normal = normalize(mix(s.normal, r.normal, wet));
            s.rough = mix(s.rough, r.rough, wet);
        }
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
/// Ground that would fill the mouth of a tunnel.
fn in_the_way(rel: vec3f) -> bool {
    for (var k = 0; k < 4; k++) {
        let half_ = f.bore_at[k].w;
        if half_ <= 0. { break; }
        let p = from_mouth(rel, k);
        // Behind the portal the road has a surface of its own. In front of it the road may climb.
        let floor_ = select(0.3 + 0.08 * p.x, -1.5, p.x < -0.15);
        if p.x < 7. && p.x > -f.bore_way[k].z && in_the_arch(p, half_) && p.z > floor_ { return true; }
    }
    return false;
}
@fragment fn near_fragment(v: Out) -> @location(0) vec4f { return close_by(v); }
/// The same ground where a tunnel is cut into it. Only patches around a mouth pay for that.
@fragment fn open_fragment(v: Out) -> @location(0) vec4f {
    let colour = close_by(v);
    if in_the_way(v.rel) { discard; }
    return colour;
}
fn close_by(v: Out) -> vec4f {
    outdoors = true;
    // First and last texels lie exactly on the edges.
    let fine = (v.on * 256. + 0.5) / 257.;
    let coarse = (v.on * 128. + 0.5) / 129.;
    let slot = v.slots.x;
    let c = textureSample(sheet_colour, smooth_clamp, fine, slot);
    let slope = textureSample(sheet_slope, smooth_clamp, fine, slot);
    var depth = (textureSample(sheet_water, smooth_clamp, fine, slot).x * 255. - 100.) / 80.;
    let look = Look(c.rgb, 1500. + 4000. * c.a, upright(slope.xy), slope.z, depth,
        textureSample(sheet_ground, smooth_clamp, coarse, slot), textureSample(sheet_kinds, smooth_clamp, coarse, slot));
    let w = wrapped(v.rel);
    let far = length(v.rel);
    let pixel = max(length(dpdx(v.rel)), length(dpdy(v.rel)));
    var road = vec4f(0., 0., 3., 0.);
    if v.slots.y >= 0 { road = road_at(v.on, v.slots.y); }
    // The edge jitter plus offset in roadway is at most 0.54 m. Inside
    // that margin the asphalt replaces the entire ground material.
    let sealed = (u32(road.w + 0.5) & 7u) <= 3u;
    var s = surface(v.rel, look.normal, look.colour, 0.92);
    s.open = look.open;
    if !sealed || road.z > -0.54 - max(pixel, 0.02) {
        s = painted(whitened(material(look, w, far), look, w), look, v.rel);
        if look.kind.y > 0.15 && depth < 0.4 && road.z > 0. {
            let shingle = textureSampleLevel(scans, smooth_repeat, w.xz / 8., PEBBLES,
                clamp(log2(max(1., pixel * 128.)), 0., 9.));
            let amount = smoothstep(0.15, 0.91, look.kind.y) * smoothstep(0., 2., road.z)
                * (1. - smoothstep(0.05, 0.4, depth));
            let grit = noise_at(w.xz / 64., log2(max(1., pixel * 8.)));
            let stones = mix(vec3f(0.082, 0.086, 0.089), vec3f(0.39, 0.35, 0.28),
                smoothstep(0.21, 0.75, grit.y * 0.6 + grit.z * 0.4 + (shingle.b - 0.5) * 1.3));
            s.albedo = mix(s.albedo, stones * shingle.a, amount * 0.74);
            s.normal = normalize(s.normal + vec3f(shingle.r - 0.5, 0., shingle.g - 0.5) * amount * 1.7);
        }
        // A broken line of wet shingle follows the shoreline.
        if depth > -1.2 && depth < 0.95 {
            let shingle = noise_at(w.xz / 32., log2(max(1., pixel * 16.)));
            let bank = noise_at(w.xz / 8., log2(max(1., pixel * 64.)));
            let edge = 1. - smoothstep(0.1, 0.95, abs(depth));
            let irregular = (bank.x - 0.5) * 0.42 + (shingle.x - 0.5) * 1.04;
            depth += irregular * edge * smoothstep(0., 1., road.z);
            s.albedo *= 1. + edge * ((bank.z - 0.5) * 0.68 - 0.16);
        }
        s.albedo *= 1. - 0.48 * smoothstep(-0.38, 0., depth);
    }
    if road.z < 2.5 { s = roadway(s, road, w, far, pixel); }
    s = weathered(s);
    if g.tracks.z > 0. && far < 65. && depth < 0. {
        let uv = (v.rel.xz - g.tracks.xy) * g.tracks.z + g.tracks.w;
        let border = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
        if border < 0.5 {
            let mask = textureSampleLevel(prints, smooth_clamp, uv, 0, 0.).x;
            let ink = mask * (1. - smoothstep(0.33, 0.5, border)) * (1. - smoothstep(38., 65., far));
            s.albedo *= 1. - ink * (0.69 + noise_at(w.xz, 2.).y * 0.5);
        }
    }
    if depth > 0. {
        let r = river(s, w, depth, far, look.normal.xz * 4., pixel);
        let k = smoothstep(0., clamp(pixel * 0.16, 0.12, 0.56), depth);
        s.albedo = mix(s.albedo, r.albedo, k);
        s.normal = normalize(mix(s.normal, r.normal, k));
        s.face = r.face;
        s.rough = mix(s.rough, r.rough, k);
        s.open = mix(s.open, r.open, k);
    }
    if g.size.w > 0.5 { return study(v, look.normal, s.albedo); }
    return finish(sunlight_on_land(s, far), v.rel);
}
