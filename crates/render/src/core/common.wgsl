// Put in front of every shader. Places are measured from the eye ("rel"), Y up, −Z north. Light is linear.
struct Frame {
    clip_from_rel: mat4x4f,
    rel_from_clip: mat4x4f,
    cascades: array<mat4x4f, 3>,
    texels: vec4f,       // metres of a shadow texel in each map
    eye: vec4f,          // world x and z wrapped at 4096 m, true height, seconds wrapped at 4096
    gaze: vec4f,         // forward, radians that a pixel covers
    caster: vec4f,       // toward the sun or moon, share of light that casts shadows
    sun: vec4f,          // toward the sun, night
    sunlight: vec4f,     // on a white surface that faces it, exposure
    above: vec4f,        // sky light on a white surface that faces up, lightning
    below: vec4f,        // light from the ground, above a half while the eye is inside a tunnel
    top: vec4f,          // zenith, cloud cover
    edge: vec4f,         // horizon, rainbow
    glow: vec4f,         // light around the sun, wind
    air: vec4f,          // haze at sea level, least haze, share of finished clouds, detail quality
    deck: vec4f,         // middle and half thickness of hillside cloud, its density, falling rain
    drift: vec4f,        // how far clouds have moved, falling snow, -
    ground: vec4f,       // wet, fresh snow, height above which snow lies, meltwater
    more: vec4f,         // ice, background scattering, hour, -
    shade_at: vec4f,     // middle of the near and the far shade map
    shade_of: vec4f,     // metres across each, phase between now and later, -
    focus: vec4f,        // the player, number of lamps
    lamp_at: vec4f,      // headlamps, power
    lamp_to: vec4f,      // direction, high beam
    grid: vec4f,         // corner of the lamp grid, metres per square, squares a side
    size: vec4f,         // picture, and one over it
    around: vec4f,       // light from the hills where they hide the sky, light from windows
    // The nearest mouths of tunnels. While the eye is inside one, its two ends come first.
    bore_at: array<vec4f, 4>,   // from the eye, half the width of the opening or 0
    bore_way: array<vec4f, 4>,  // the way out along x and z, metres of ground to cut away behind it, how it bends
    bore_climb: vec4f,          // how steeply the road rises on its way out of each
    bore_long: vec4f,           // metres from each of them to the other end of its tunnel
}
struct Lamp { at: vec3f, reach: f32, colour: vec3f, edge: f32, toward: vec3f, beam: f32 }

@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var sun_map: texture_depth_2d_array;
@group(0) @binding(2) var sun_compare: sampler_comparison;
@group(0) @binding(3) var shade_map: texture_2d_array<f32>;
@group(0) @binding(4) var smooth_clamp: sampler;
@group(0) @binding(5) var smooth_repeat: sampler;
@group(0) @binding(6) var noise_map: texture_2d<f32>;
@group(0) @binding(7) var<storage, read> lamps: array<Lamp>;
@group(0) @binding(8) var<storage, read> lamp_cells: array<vec4u>;
@group(0) @binding(9) var clouds_new: texture_2d<f32>;
@group(0) @binding(10) var clouds_old: texture_2d<f32>;

const PI = 3.14159265;

fn saturate1(v: f32) -> f32 { return clamp(v, 0., 1.); }
fn square(v: f32) -> f32 { return v * v; }
fn luminance(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
/// Where a place lies in the world, wrapped so that numbers stay small. Patterns must repeat in 4096 m.
fn wrapped(rel: vec3f) -> vec3f { return vec3f(rel.x + f.eye.x, rel.y + f.eye.y, rel.z + f.eye.z); }
fn hash21(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn hash22(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
/// Even noise over the screen, for fading things out without blending.
fn dither(pixel: vec2f) -> f32 { return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715)))); }
/// Four channels of noise: broad lumps, medium lumps, cells, fine grain. Repeats every `p` of 1.
fn noise(p: vec2f) -> vec4f { return textureSample(noise_map, smooth_repeat, p); }
fn noise_at(p: vec2f, level: f32) -> vec4f { return textureSampleLevel(noise_map, smooth_repeat, p, level); }

// ---- shadows ----

fn sun_tap(uv: vec2f, i: i32, depth: f32) -> f32 {
    return textureSampleCompareLevel(sun_map, sun_compare, uv, i, depth);
}
/// Smooth comparison filtering for the three shadow maps.
fn sun_soft(q: vec3f, i: i32) -> f32 {
    let size = f32(textureDimensions(sun_map).x);
    let at = vec2f(q.x, -q.y) * 0.5 * size + 0.5 * size;
    let base = floor(at + 0.5);
    let s = at + 0.5 - base.x * vec2f(1., 0.) - base.y * vec2f(0., 1.);
    let b = (base - 0.5) / size;
    // Keep the wide contact filter near the camera. For larger world-space
    // texels reconstruct a 3x3 tent with four hardware comparison samples.
    if i > 0 {
        let w0 = vec2f(3.) - s;
        let w1 = vec2f(1.) + s;
        let lo = b + ((vec2f(2.) - s) / w0 - 1.) / size;
        let hi = b + (s / w1 + 1.) / size;
        return (w0.x * w0.y * sun_tap(lo, i, q.z)
              + w0.x * w1.y * sun_tap(vec2f(lo.x, hi.y), i, q.z)
              + w1.x * w0.y * sun_tap(vec2f(hi.x, lo.y), i, q.z)
              + w1.x * w1.y * sun_tap(hi, i, q.z)) / 16.;
    }
    let uw = vec3f(4. - 3. * s.x, 7., 1. + 3. * s.x);
    let u = vec3f((3. - 2. * s.x) / uw.x - 2., (3. + s.x) / uw.y, s.x / uw.z + 2.) / size;
    let vw = vec3f(4. - 3. * s.y, 7., 1. + 3. * s.y);
    let v = vec3f((3. - 2. * s.y) / vw.x - 2., (3. + s.y) / vw.y, s.y / vw.z + 2.) / size;
    var sum = 0.;
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) {
            sum += uw[x] * vw[y] * sun_tap(b + vec2f(u[x], v[y]), i, q.z);
        }
    }
    return sum / 144.;
}
/// Share of sunlight that nearby things let through. `normal` is that of the surface as built, without bumps.
fn sun_near(rel: vec3f, normal: vec3f) -> f32 {
    if f.caster.w <= 0. { return 1.; }
    let slope = 1. - saturate1(dot(normal, f.caster.xyz));
    for (var i = 0; i < 3; i++) {
        let lifted = rel + normal * f.texels[i] * (0.9 + 2.1 * slope);
        let q = (f.cascades[i] * vec4f(lifted, 1.)).xyz;
        let rim = max(abs(q.x), abs(q.y));
        if rim > 0.985 || q.z <= 0. || q.z >= 1. { continue; }
        let depth = vec3f(q.xy, q.z - 0.00006 * f32(1 + i * 2));
        if i == 2 {
            // The last map fades out where it ends.
            return mix(sun_soft(depth, 2), 1., smoothstep(0.86, 0.985, rim));
        }
        let here = sun_soft(depth, i);
        let blend = smoothstep(0.86, 0.985, rim);
        if blend <= 0. { return here; }
        let r = (f.cascades[i + 1] * vec4f(rel + normal * f.texels[i + 1] * (0.9 + 2.1 * slope), 1.)).xyz;
        return mix(here, sun_soft(vec3f(r.xy, r.z - 0.00006 * f32(3 + i * 2)), i + 1), blend);
    }
    return 1.;
}
// Keep the low sun, fog and night palettes independent of clear mountain daylight.
fn mountain_day() -> f32 {
    return smoothstep(0.13, 0.51, f.sun.y) * (1. - smoothstep(0.44, 0.83, f.top.w))
        * (1. - smoothstep(0.000045, 0.00032, f.air.y));
}

/// Shares of sunlight and of open sky that the mountains leave.
fn hills(rel: vec3f) -> vec3f {
    let near = (rel.xz - f.shade_at.xy) / f.shade_of.x;
    let far = (rel.xz - f.shade_at.zw) / f.shade_of.y;
    let a = textureSampleLevel(shade_map, smooth_clamp, near + 0.5, 0, 0.);
    let b = textureSampleLevel(shade_map, smooth_clamp, far + 0.5, 1, 0.);
    let s = mix(b, a, smoothstep(0.49, 0.44, max(abs(near.x), abs(near.y))));
    // Broad patches of shade across the valley. Project along the sun so
    // trees, roads, cliffs and houses receive the same moving light.
    let daylight = mountain_day() * smoothstep(0.07, 0.41, f.top.w);
    var sun = mix(s.x, s.y, f.shade_of.z);
    if daylight > 0. {
        let w = wrapped(rel);
        let over = w.xz + (1500. - w.y) * f.sun.xz / max(f.sun.y, 0.25);
        let vapour = noise_at(over / 2048. + f.drift.xy * 0.57, 1.);
        let shade = smoothstep(0.45, 0.67, vapour.x * 0.79 + vapour.y * 0.21);
        sun *= mix(1., 1.08 - shade * 0.54, daylight);
    }
    return vec3f(sun, s.z, s.w);
}

// ---- sky and air ----

// Warm low-angle sunlight in the air, strongest near the solar azimuth.
fn afterglow(ray: vec3f) -> vec3f {
    let low = (1. - smoothstep(0.08, 0.36, f.sun.y)) * smoothstep(-0.1, 0.035, f.sun.y);
    let toward = max(0., dot(ray, f.sun.xyz));
    let band = 1. - smoothstep(0., 0.39, abs(ray.y));
    return vec3f(1., 0.48, 0.04) * low * band * (0.15 + 1.85 * pow(toward, 6.)) * (1. - f.top.w);
}
fn gradient(ray: vec3f) -> vec3f {
    let height = max(ray.y, 0.);
    let toward = max(dot(ray, f.sun.xyz), 0.);
    let base = mix(f.edge.rgb, f.top.rgb, smoothstep(0., 0.5, pow(height, 0.72)));
    let low = smoothstep(0.75, 0., height) * 0.8 + 0.2;
    let horizon = vec3f(1.27, 1.42, 1.56);
    let blue = mix(horizon, vec3f(0.87, 1.06, 1.10), smoothstep(0., 0.29, height));
    return base * mix(vec3f(1.), blue, mountain_day()) + afterglow(ray) + f.glow.rgb * (pow(toward, 5.) * 0.36 + toward * toward * 0.1) * low;
}
/// Colour of the air itself, seen level.
fn air_colour(ray: vec3f) -> vec3f {
    let toward = max(dot(ray, f.sun.xyz), 0.);
    return 0.26 * afterglow(ray) + mix(f.edge.rgb, f.top.rgb, smoothstep(0.02, 0.6, ray.y) * 0.7) + f.glow.rgb * (pow(toward, 5.) * 0.4 + toward * toward * 0.11);
}
fn cloud_uv(ray: vec3f) -> vec2f { return vec2f(atan2(ray.x, -ray.z) / (2. * PI) + 0.5, clamp(1. - sqrt(saturate1(ray.y)), 0.0015, 0.9985)); }
/// Light of the clouds in a direction, and what they let through.
fn clouds(ray: vec3f) -> vec4f {
    if ray.y <= 0. { return vec4f(0., 0., 0., 1.); }
    let uv = cloud_uv(ray);
    return mix(textureSampleLevel(clouds_old, smooth_repeat, uv, 0.), textureSampleLevel(clouds_new, smooth_repeat, uv, 0.), f.air.z);
}
/// The same with a wider brush, for the sky itself, where single texels of the map would show.
fn clouds_smooth(ray: vec3f) -> vec4f {
    if ray.y <= 0. { return vec4f(0., 0., 0., 1.); }
    let uv = cloud_uv(ray);
    let t = 0.32 / vec2f(textureDimensions(clouds_new));
    var sum = vec4f(0.);
    for (var k = 0u; k < 4u; k++) {
        let at = uv + (vec2f(f32(k & 1u), f32(k >> 1u)) * 2. - 1.) * t;
        sum += mix(textureSampleLevel(clouds_old, smooth_repeat, at, 0.), textureSampleLevel(clouds_new, smooth_repeat, at, 0.), f.air.z);
    }
    return sum * 0.25;
}
/// What a mirror shows: sky and clouds above, dim land below. Rough ones blur it.
fn mirrored(ray: vec3f, rough: f32) -> vec3f {
    let up = vec3f(ray.x, max(ray.y, 0.02), ray.z);
    let c = clouds(up);
    let sky = gradient(up) * mix(c.a, 1. - 0.5 * f.top.w, rough) + c.rgb * (1. - rough * 0.5);
    let land = f.below.rgb * 0.32 + f.above.rgb * 0.05;
    let width = 0.04 + rough * 0.7;
    return mix(land, sky, smoothstep(-width, width, ray.y));
}
/// Metres above the sea where haze ends. The highest summit has 1170.
const CEILING = 1500.;
/// How much of whatever lies at a place reaches the eye.
fn clearness(rel: vec3f) -> f32 {
    let far = length(rel);
    let from_ = f.eye.y / 320.;
    let rise = rel.y / 320.;
    let level = exp(-from_);
    var thick = level;
    if abs(rise) > 0.02 { thick = (level - exp(-from_ - rise)) / rise; }
    // From above the summits only the way below them leads through haze.
    let low = f.eye.y + rel.y;
    let hazy = select(1., saturate1((CEILING - low) / max(f.eye.y - low, 1.)), f.eye.y > CEILING);
    // Keep a blue veil between ridges even where valley fog has thinned.
    // Fade it out gradually for the survey camera high above the map.
    let survey = 1. - smoothstep(2000., 15000., f.eye.y);
    // Molecular scattering remains above the valley haze. Attenuate the
    // additional daylight term near the observer and in aerial map views.
    let high_air = mountain_day() * smoothstep(420., 3400., far) * 0.000127;
    let thin = smoothstep(630., 1030., low);
    let dry = (thick * f.air.x + f.more.y + high_air * (1. - thin * 0.48)) * survey;
    let depth = far * (dry * mix(0.5, 1., smoothstep(120., 1950., far)) + hazy * f.air.y);
    if f.deck.z <= 0. { return exp(-depth); }
    // Cloud lies in a ragged layer along the hillsides.
    let w = wrapped(rel);
    let wisp = (noise_at(w.xz / 1024. + f.drift.xy * 0.02, 1.).x - 0.5) * 60.;
    let lo = f.deck.x - f.deck.y + wisp;
    let hi = f.deck.x + f.deck.y + wisp;
    let drop = abs(rel.y);
    let within = abs(clamp(w.y, lo, hi) - clamp(f.eye.y, lo, hi));
    let share = select(within / max(drop, 1.5), step(lo, f.eye.y) * step(f.eye.y, hi), drop < 1.5);
    let inside = smoothstep(0., 34., max(within, f.deck.y - abs(f.eye.y - f.deck.x)));
    return exp(-depth - far * share * inside * f.deck.z);
}
/// Where a place is as seen from a mouth: metres out of it, to the left, and above its road.
fn from_mouth(rel: vec3f, k: i32) -> vec3f {
    let d = rel - f.bore_at[k].xyz;
    let way = f.bore_way[k];
    let out = dot(d.xz, way.xy);
    return vec3f(out, d.x * way.y - d.z * way.x - way.w * out * out, d.y - f.bore_climb[k] * out);
}
/// Whether a place lies under the arch, which is close enough to an ellipse above its straight walls.
fn in_the_arch(p: vec3f, half_: f32) -> bool {
    let wide = p.y / (half_ + 0.35);
    let tall = max(p.z - 3.1, 0.) / 3.4;
    return wide * wide + tall * tall < 1.;
}
/// Set by whatever is never inside a tunnel, however close to one it lies.
var<private> outdoors: bool = false;
/// Set by what knows for itself how many metres it is inside.
var<private> known_depth: f32 = -1.;
/// How far a place is inside a tunnel: 0 in the open and 1 where no daylight comes.
fn shut_in(rel: vec3f) -> f32 {
    if f.bore_at[0].w <= 0. || outdoors { return 0.; }
    if known_depth >= 0. { return smoothstep(-1., 30., known_depth); }
    var deep = -9.;
    // From inside nothing but the tunnel can be seen between its ends.
    if f.below.w > 0.5 { deep = -max(from_mouth(rel, 0).x, from_mouth(rel, 1).x); }
    for (var k = 0; k < 4; k++) {
        let half_ = f.bore_at[k].w;
        if half_ <= 0. { break; }
        let p = from_mouth(rel, k);
        // Farther in than this a bend may have led the tunnel elsewhere, and nobody outside can tell.
        if p.x < 0. && p.x > -110. && p.z > -2. && in_the_arch(p, half_) { deep = max(deep, min(-p.x, f.bore_long[k] + p.x)); }
    }
    return smoothstep(-1., 30., deep);
}
/// What lamps under the roof of a tunnel give to whatever passes below them.
const TUNNEL_LAMPS = vec3f(1., 0.66, 0.34);

/// Puts the air between a surface and the eye.
fn aerial(colour: vec3f, rel: vec3f) -> vec3f {
    let clear = 1. - (1. - clearness(rel)) * 0.985;
    let ray = normalize(rel);
    let toward = max(0., dot(ray, f.sun.xyz));
    let glare = pow(toward, 12.);
    let warmth = max(glare * 0.45, smoothstep(2500., 8000., length(rel)));
    // Mist in moonlight is brighter than the dark land behind it.
    let near_tint = mix(vec3f(0.46, 0.72, 1.14), vec3f(1.05, 1.35, 1.6), saturate((-0.08 - f.sun.y) / 0.16));
    let tint = mix(near_tint, vec3f(1.), warmth);
    let sky_light = air_colour(ray);
    let sky = sky_light * mix(tint, vec3f(1.), saturate1(f.air.y * 600.));
    // Blue mids separate successive ridges. Approach the sky only on the
    // last ridge, preserving the contrast of sunlit snow above the valley.
    let veil = mix(vec3f(0.18, 0.45, 0.84), vec3f(1.22, 1.38, 1.51), smoothstep(0.60, 1., 1. - clear));
    let scatter = mix(sky, sky_light * veil, mountain_day() * (1. - 0.6 * glare));
    return mix(scatter * (1. - 0.9 * shut_in(rel)), colour, clear);
}

// ---- surfaces ----

struct Surface {
    rel: vec3f,
    /// As built, for shadows, and with bumps, for light.
    face: vec3f,
    normal: vec3f,
    albedo: vec3f,
    rough: f32,
    metal: f32,
    /// Share of the sky that small hollows leave.
    open: f32,
    /// Share of sunlight that shines through from behind, as leaves let it.
    through: f32,
    glow: vec3f,
    /// How much of the light from windows reaches it.
    homely: f32,
}
fn surface(rel: vec3f, normal: vec3f, albedo: vec3f, rough: f32) -> Surface {
    return Surface(rel, normal, normal, albedo, rough, 0., 1., 0., vec3f(0.), 1.);
}
fn specular(n: vec3f, v: vec3f, l: vec3f, rough: f32, f0: vec3f) -> vec3f {
    let a = max(rough * rough, 0.0025);
    let h = normalize(v + l);
    let nl = saturate1(dot(n, l));
    let nv = saturate1(dot(n, v)) + 1e-4;
    let nh = saturate1(dot(n, h));
    let a2 = a * a;
    let d = a2 / (PI * square(nh * nh * (a2 - 1.) + 1.));
    let vis = 0.5 / (nl * sqrt(nv * nv * (1. - a2) + a2) + nv * sqrt(nl * nl * (1. - a2) + a2) + 1e-5);
    return (f0 + (1. - f0) * pow(1. - saturate1(dot(v, h)), 5.)) * d * vis * nl;
}
/// Share of mirrored surroundings that a surface shows.
fn sheen(f0: vec3f, rough: f32, nv: f32) -> vec3f {
    let c = vec4f(-1., -0.0275, -0.572, 0.022) * rough + vec4f(1., 0.0425, 1.04, -0.04);
    let a = min(c.x * c.x, exp2(-9.28 * nv)) * c.x + c.y;
    let ab = vec2f(-1.04, 1.04) * a + c.zw;
    return f0 * ab.x + ab.y;
}
/// The player's own beams: wide and low with a sharp top edge, as dipped beams are.
fn headlamps(rel: vec3f, normal: vec3f) -> vec3f {
    if f.lamp_at.w <= 0. { return vec3f(0.); }
    let v = rel - f.lamp_at.xyz;
    let far = max(length(v), 0.5);
    let ahead = dot(v, f.lamp_to.xyz);
    let side = (v.x * f.lamp_to.z - v.z * f.lamp_to.x) / max(ahead, 0.3);
    let rise = (v.y - ahead * f.lamp_to.y) / max(ahead, 0.3);
    let spread = exp(-4.2 * side * side) * (smoothstep(0.1, -0.035, rise) * 0.94 + smoothstep(0.5, 0., rise) * 0.06) * smoothstep(0.4, 2.2, ahead);
    let met = max(-dot(normal, v / far), 0.) * 0.75 + 0.25;
    var light = vec3f(1., 0.87, 0.68) * spread / (1. + far * far * 0.0042);
    if f.lamp_to.w > 0. {
        // High beam: narrower, far longer, and with no edge above. The lamps on the roof are whiter.
        let along = exp(-11. * side * side) * smoothstep(0.34, 0.02, rise) * smoothstep(1., 9., ahead);
        light += vec3f(1., 0.93, 0.8) * f.lamp_to.w * along * 2.3 / (1. + far * far * 0.0005);
    }
    return light * f.lamp_at.w * met;
}
/// Everything that lamps add, with `f0` for the shine of wet and polished surfaces.
fn lamplight(s: Surface, v: vec3f, f0: vec3f) -> vec3f {
    var sum = headlamps(s.rel, s.normal) * s.albedo * (1. - s.metal);
    if f.focus.w < 1. { return sum; }
    let cell = floor((s.rel.xz - f.grid.xy) / f.grid.z);
    if any(cell < vec2f(0.)) || any(cell >= vec2f(f.grid.w)) { return sum; }
    let packed = lamp_cells[u32(cell.y) * u32(f.grid.w) + u32(cell.x)];
    let count = packed.x & 0xffffu;
    for (var i = 0u; i < count; i++) {
        let word = packed[(i + 1u) / 2u];
        let lamp = lamps[select(word & 0xffffu, word >> 16u, ((i + 1u) & 1u) == 1u)];
        let to = lamp.at - s.rel;
        let far = length(to);
        if far >= lamp.reach { continue; }
        let l = to / max(far, 0.01);
        let ends = square(1. - square(square(far / lamp.reach)));
        if lamp.beam > 0.5 {
            // The headlamps of others have the shape of the player's own.
            let ahead = -dot(to, lamp.toward);
            if ahead < 0.4 { continue; }
            let side = (to.z * lamp.toward.x - to.x * lamp.toward.z) / ahead;
            let rise = (-to.y - ahead * lamp.toward.y) / ahead;
            let spread = exp(-lamp.edge * side * side) * (smoothstep(0.1, -0.035, rise) * 0.94 + smoothstep(0.5, 0., rise) * 0.06) * smoothstep(0.4, 2.2, ahead);
            let met = saturate1(dot(s.normal, l)) * 0.75 + 0.25;
            let beam = lamp.colour * ends * spread / (1. + far * far * 0.0055);
            sum += beam * (met * s.albedo * (1. - s.metal) + specular(s.normal, v, l, max(s.rough, 0.12), f0));
            continue;
        }
        let power = lamp.colour * ends / (1. + far * far * 0.12);
        sum += power * (s.albedo * (1. - s.metal) * (saturate1(dot(s.normal, l)) * 0.85 + 0.15 * s.through) + specular(s.normal, v, l, max(s.rough, 0.12), f0) * PI);
    }
    return sum;
}
/// Light from the sky and the land on a white surface. `up` is the height of its normal, `open` the share of sky that no mountain hides.
fn skylight(up: f32, open: f32) -> vec3f {
    return mix(f.below.rgb, f.above.rgb, up * 0.5 + 0.5) * open + f.around.rgb * (1. - open);
}
/// Warm light that falls out of windows onto the ground around.
fn homelight(near: f32) -> vec3f { return vec3f(1., 0.5, 0.17) * near * near * f.around.w; }
// Fixed per room, including the painted windows on distant houses. Most
// homes use tungsten, mixed with LEDs and the occasional cool shop tube.
fn window_light(luck: f32) -> vec3f {
    let bulb = fract(luck * 47.3);
    if bulb < 0.54 { return mix(vec3f(1.15, 0.42, 0.16), vec3f(1., 0.74, 0.45), bulb / 0.54); }
    if bulb < 0.75 { return vec3f(0.91, 0.84, 0.76); }
    if bulb < 0.91 { return vec3f(0.52, 0.76, 1.16); }
    if bulb < 0.96 { return vec3f(0.48, 0.91, 0.78); }
    return vec3f(1.12, 0.45, 0.34);
}

/// Light that a surface sends to the eye, before the air gets at it.
fn lit(s: Surface) -> vec3f {
    let v = -normalize(s.rel);
    let hill = hills(s.rel);
    let shut = shut_in(s.rel);
    let dark = 1. - shut;
    let sun = hill.x * dark * sun_near(s.rel, s.face);
    let enclosed = s.open * mix(1., 0.03, shut);
    let open = enclosed * hill.y;
    let f0 = mix(vec3f(0.04), s.albedo, s.metal);
    let body = s.albedo * (1. - s.metal);
    let facing = dot(s.normal, f.caster.xyz);
    var light = body * f.sunlight.rgb * max(facing, 0.) * sun;
    // Leaves glow when the sun stands behind them.
    let behind = saturate1(-facing * 0.6 + 0.4) * (0.35 + 0.65 * pow(saturate1(-dot(v, f.caster.xyz)), 3.));
    light += body * vec3f(1.05, 1.1, 0.6) * f.sunlight.rgb * s.through * behind * sun;
    light += specular(s.normal, v, f.caster.xyz, s.rough, f0) * f.sunlight.rgb * PI * sun;
    light += body * (skylight(s.normal.y, hill.y) + homelight(hill.z) * s.homely) * enclosed;
    light += body * TUNNEL_LAMPS * shut * s.open * (0.20 + 0.09 * s.normal.y);
    let nv = saturate1(dot(s.normal, v));
    light += mirrored(reflect(-v, s.normal), s.rough) * sheen(f0, s.rough, nv) * open;
    return light + lamplight(s, v, f0) + s.glow;
}
/// What is written to the picture: light as the eye is set for it. Extreme highlights are held back, because four samples
/// cannot smooth them. Whatever blends or draws without `finish` has to call this itself.
fn exposed(colour: vec3f) -> vec3f { return min(colour * f.sunlight.w, vec3f(24.)); }
/// Finishes a pixel of a surface: air in front of it, then exposure.
fn finish(colour: vec3f, rel: vec3f) -> vec4f { return vec4f(exposed(aerial(colour, rel)), 1.); }

/// Rain darkens whatever soaks it up and makes it shine. `soak` is 1 for soil and stone, 0 for steel.
fn soaked(s: Surface, wet: f32, soak: f32) -> Surface {
    var o = s;
    o.albedo = s.albedo * mix(1., 0.62, wet * soak);
    o.rough = mix(s.rough, 0.16 + 0.2 * soak, wet * saturate1(s.normal.y + 0.35));
    return o;
}
/// Share of a surface that fresh snow covers, by its height above the sea and how level it is.
fn snowed(rel: vec3f, normal: vec3f) -> f32 {
    let y = rel.y + f.eye.y;
    return f.ground.y * smoothstep(f.ground.z - 28., f.ground.z + 28., y) * smoothstep(0.35, 0.75, normal.y);
}
