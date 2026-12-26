// Each lamp is a soft disc that faces the camera, and stays visible from far away as lamps do.
struct Glare { at: vec3f, size: f32, tone: vec4f }
@group(1) @binding(0) var<storage, read> glares: array<Glare>;

struct Out { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) tone: vec3f }
@vertex fn vertex(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Out {
    let g = glares[i];
    let uv = vec2f(select(-1., 1., k == 1u || k == 2u || k == 4u), select(-1., 1., k == 2u || k == 4u || k == 5u));
    let far = length(g.at);
    let back = -g.at / max(far, 0.01);
    let right = normalize(cross(vec3f(0., 1., 0.), back));
    let up = cross(back, right);
    let size = g.size * (far * 0.0032 + 0.34);
    let p = g.at + (right * uv.x + up * uv.y) * size + back * 0.25;
    return Out(f.clip_from_rel * vec4f(p, 1.), uv, g.tone.rgb * g.tone.w * exp(-far / 900.) * clearness(g.at));
}
@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let d = length(v.uv);
    let core = smoothstep(0.32, 0., d) * 1.8 + pow(smoothstep(1., 0., d), 3.) * 0.55;
    return vec4f(min(v.tone * core * 1.6, vec3f(12.)), 0.);
}
