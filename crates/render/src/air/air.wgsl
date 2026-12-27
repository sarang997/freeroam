// Whatever fills the air: rain, snow, grit, splashes, dust, spray and lightning.
struct Shower {
    gone: vec4f,     // metres that everything has moved along, strength
    rush: vec4f,     // movement as the eye sees it, seconds that an eye blurs over
    form: vec4f,     // width, wander, metres at which it fades out, opacity
    tint: vec4f,     // colour, 1 for streaks and 0 for flakes
}
struct Setup { showers: array<Shower, 3>, right: vec4f, up: vec4f }
struct Puff { at: vec3f, age: f32, velocity: vec3f, size: f32, colour: vec3f, opacity: f32, gravity: f32, life: f32, luck: f32, wet: f32 }
struct Splash { at: vec3f, age: f32 }
struct Piece { from_: vec3f, wide: f32, to: vec3f, glow: f32 }
@group(1) @binding(0) var<uniform> air: Setup;
@group(1) @binding(1) var<storage, read> puffs: array<Puff>;
@group(1) @binding(2) var<storage, read> splashes: array<Splash>;
@group(1) @binding(3) var<storage, read> pieces: array<Piece>;

const BOX = vec3f(32., 18., 32.);

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) colour: vec3f,
    @location(2) @interpolate(flat) look: vec4f,
}
const HIDDEN = Out(vec4f(0., 0., -1., 1.), vec2f(0.), vec3f(0.), vec4f(0.));

fn quad(i: u32) -> vec2f { return array<vec2f, 6>(vec2f(-0.5, -0.5), vec2f(0.5, -0.5), vec2f(0.5, 0.5), vec2f(-0.5, -0.5), vec2f(0.5, 0.5), vec2f(-0.5, 0.5))[i]; }
fn luck4(i: u32) -> vec4f {
    let a = hash22(vec2f(f32(i % 251u) + 0.5, f32(i / 251u) + 7.5));
    let b = hash22(vec2f(f32(i % 239u) + 91.5, f32(i / 239u) + 31.5));
    return vec4f(a, b);
}
/// Light on something small, from all sides.
fn glimmer(rel: vec3f) -> vec3f {
    let s = surface(rel, vec3f(0., 1., 0.), vec3f(1.), 1.);
    var near = headlamps(rel, vec3f(0.)) * 2.2;
    if f.focus.w >= 1. { near += lamplight(s, vec3f(0., 1., 0.), vec3f(0.)) * 0.6 - headlamps(rel, vec3f(0., 1., 0.)) * 0.6; }
    return f.above.rgb * 0.62 + f.below.rgb * 0.3 + f.sunlight.rgb * 0.14 + near;
}

@vertex
fn fall_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let k = i >> 16u;
    let s = air.showers[k];
    let luck = luck4((i & 0xffffu) + k * 9001u);
    // The first pieces are always there, and the rest come as it falls harder.
    let there = smoothstep(0., 0.12, s.gone.w - luck.x * 0.88);
    if there <= 0. { return HIDDEN; }
    // Each piece keeps its place in the world while the box moves along with the eye.
    let free = luck.yzw * BOX + s.gone.xyz * (luck.w * 0.3 + 0.85) - f.eye.xyz;
    let turn = luck.w * 6.283;
    let swing = vec3f(sin(-1.1 * s.gone.y + turn * 3.), 0., sin(-0.83 * s.gone.y + turn * 5.)) * s.form.y;
    let place = (fract(free / BOX) - 0.5) * BOX + swing;
    let far = length(place);
    let away = s.rush.xyz * s.rush.w;
    let long = length(away);
    let axis = away / max(long, 1e-4);
    let side = normalize(cross(axis, place / max(far, 1e-3)) + vec3f(1e-5, 0., 0.));
    // Never thinner than a pixel. Pieces that would be are fainter instead.
    let width = (luck.y * 0.7 + 0.65) * s.form.x;
    let wide = max(width, far * f.gaze.w * 1.1);
    let q = quad(v);
    let rel = place + side * q.x * wide + axis * q.y * (long + wide);
    let seen = smoothstep(0.35, 1.3, far) * smoothstep(s.form.z, s.form.z * 0.62, far) * width / wide;
    let stretched = max(s.tint.w, smoothstep(s.form.x * 1.5, s.form.x * 4., long));
    return Out(f.clip_from_rel * vec4f(rel, 1.), q, exposed(s.tint.rgb * glimmer(place)), vec4f(seen * there * s.form.w, stretched, 0., 0.));
}
@fragment
fn fall_fragment(v: Out) -> @location(0) vec4f {
    let round = smoothstep(0.5, 0.15, length(v.uv));
    let streak = smoothstep(0.5, 0.1, abs(v.uv.x)) * smoothstep(0.5, 0.25, abs(v.uv.y));
    return vec4f(v.colour, mix(round, streak, v.look.y) * v.look.x);
}

@vertex
fn puff_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let p = puffs[i];
    let t = p.age / p.life;
    // Air slows dust down at once. Clods and drops fly on.
    let drag = mix(1.9, 0.25, p.wet);
    let gone = (1. - exp(-p.age * drag)) / drag;
    var at = p.at + p.velocity * gone;
    at.y -= p.gravity * p.age * p.age * 0.5;
    at += vec3f(f.glow.w * 0.9, 0., -f.glow.w * 0.36) * p.age * (1. - p.wet);
    let size = p.size * mix(0.3 + 0.9 * sqrt(t), 0.55 + 0.6 * t, p.wet);
    // Dust rests on the ground and does not sink into it.
    at.y += size * 0.2 * (1. - p.wet);
    let turn = p.luck * 6.283 + p.age * (p.luck - 0.5) * 0.9;
    let q = quad(v);
    let c = vec2f(cos(turn), sin(turn));
    let r = vec2f(q.x * c.x - q.y * c.y, q.x * c.y + q.y * c.x);
    let rel = at + (air.right.xyz * r.x + air.up.xyz * r.y * mix(0.68 + 0.32 * t, 1., p.wet)) * size;
    let hill = hills(at);
    let shut = shut_in(at);
    let sun = hill.x * sun_near(at, vec3f(0., 1., 0.)) * (1. - shut);
    let ray = normalize(at);
    // Thin dust lights up when the sun stands behind it.
    let toward = 0.42 + 0.5 * pow(max(dot(ray, f.caster.xyz), 0.), 4.);
    var light = f.sunlight.rgb * sun * toward + skylight(0.4, hill.y) * mix(1., 0.03, shut) + TUNNEL_LAMPS * shut * 0.1;
    light += headlamps(at, vec3f(0.)) * 1.3;
    let fade = smoothstep(0., 0.08, t) * square(1. - t) * smoothstep(0.4, 1.6, length(at));
    return Out(f.clip_from_rel * vec4f(rel, 1.), q, exposed(aerial(p.colour * light, at)), vec4f(p.opacity * fade, p.luck, p.wet, t));
}
@fragment
fn puff_fragment(v: Out) -> @location(0) vec4f {
    let n = noise(v.uv * 0.23 + v.look.y * vec2f(7.31, 3.17));
    let r = length(v.uv) * 2.;
    let curl = noise(v.uv * 0.49 + n.xy * 0.12 + vec2f(v.look.y, -0.16 * v.look.w));
    let cloud = smoothstep(1., 0.08, r + (n.x - 0.5) * 0.73 + (curl.x - 0.5) * 0.39)
        * smoothstep(1., 0.72, r) * (0.53 + 0.59 * n.y + 0.36 * curl.y);
    let drops = smoothstep(1., 0.55, r) * smoothstep(0.42, 0.62, n.y + (1. - r) * 0.35);
    return vec4f(v.colour, saturate1(mix(cloud, drops, v.look.z) * v.look.x));
}

@vertex
fn splash_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let s = splashes[i];
    let size = s.age * 0.085 + 0.028;
    let q = quad(v);
    let rel = s.at + air.right.xyz * q.x * size + vec3f(0., (q.y + 0.42) * size * 0.75, 0.);
    return Out(f.clip_from_rel * vec4f(rel, 1.), q + 0.5, exposed(vec3f(0.9, 0.95, 1.) * glimmer(s.at)), vec4f(1. - s.age, 0., 0., 0.));
}
@fragment
fn splash_fragment(v: Out) -> @location(0) vec4f {
    // Drops fly up along a widening cone.
    let x = abs(v.uv.x - 0.5) * 2.;
    let y = v.uv.y;
    let wall = smoothstep(0.3, 0.05, abs(x - (y * 0.55 + 0.35))) * smoothstep(1., 0.25, y);
    let middle = smoothstep(0.16, 0., x) * smoothstep(0.75, 0., y);
    return vec4f(v.colour, min(wall + middle, 1.) * v.look.x * 0.62);
}

@vertex
fn bolt_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    let p = pieces[i];
    let q = quad(v);
    let along = p.to - p.from_;
    let at = p.from_ + along * (q.y + 0.5);
    let side = normalize(cross(normalize(along), normalize(at)));
    let rel = at + side * q.x * p.wide * length(at) * 0.011;
    return Out(f.clip_from_rel * vec4f(rel, 1.), q, vec3f(0.72, 0.8, 1.) * p.glow * clearness(at), vec4f(0.));
}
@fragment
fn bolt_fragment(v: Out) -> @location(0) vec4f {
    let d = abs(v.uv.x) * 2.;
    return vec4f(min(v.colour * (smoothstep(0.3, 0.05, d) * 9. + pow(smoothstep(1., 0., d), 3.) * 0.9), vec3f(24.)), 1.);
}
