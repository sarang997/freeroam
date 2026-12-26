// Headlamps so far away that they are only points of light on the mountain roads.
struct Point { at: vec3f, light: f32, tone: vec4f }
@group(1) @binding(0) var<storage, read> points: array<Point>;

struct Out { @builtin(position) clip: vec4f, @location(0) at: vec2f, @location(1) @interpolate(flat) light: vec4f }
@vertex fn vertex(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Out {
    let p = points[i];
    // A little nearer than they are, because hills far away are drawn coarsely.
    let clip = f.clip_from_rel * vec4f(p.at * 0.985, 1.);
    if clip.w <= 0. { return Out(vec4f(0., 0., -1., 1.), vec2f(0.), vec4f(0.)); }
    let radius = (0.9 + p.light * 1.1) * max(f.size.y / 900., 0.8);
    let corner = (vec2f(f32(k & 1u), f32(k >> 1u)) * 2. - 1.) * (radius + 1.);
    let place = vec4f(clip.xy + corner * 2. * f.size.zw * clip.w, clip.zw);
    return Out(place, corner, vec4f(p.tone.rgb * p.light * clearness(p.at), radius));
}
@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let d = length(v.at) / v.light.w;
    return vec4f(v.light.rgb * exp(-d * d * 1.8) * 1.5, 0.);
}
