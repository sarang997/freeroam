// Every star is a point of a pixel or two. What hides it is looked up once for the whole star.
struct Star { toward: vec3f, light: f32, colour: vec3f, luck: f32 }
@group(1) @binding(3) var<storage, read> stars: array<Star>;

struct Out { @builtin(position) clip: vec4f, @location(0) at: vec2f, @location(1) @interpolate(flat) light: vec4f }
@vertex fn vertex(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Out {
    let hidden = Out(vec4f(0., 0., -1., 1.), vec2f(0.), vec4f(0.));
    let s = stars[i];
    let ray = night.axes[0].xyz * s.toward.x + night.axes[1].xyz * s.toward.y + night.axes[2].xyz * s.toward.z;
    if ray.y < -0.01 || dot(ray, f.gaze.xyz) < 0.2 { return hidden; }
    let clip = f.clip_from_rel * vec4f(ray, 0.);
    if clip.w <= 0. || any(abs(clip.xy) > vec2f(clip.w * 1.02)) { return hidden; }
    // The faintest go first when the sky is bright.
    var light = pow(s.light, 0.62) * night.axes[0].w;
    light = max(light - 0.06 * (1.25 - min(night.axes[0].w, 1.25)), 0.);
    // Air low above the horizon swallows them and makes them tremble.
    let low = 1. - smoothstep(0., 0.5, ray.y);
    let beat = sin(night.galaxy[1].w * (3. + 5. * s.luck) + s.luck * 900.) * sin(night.galaxy[1].w * (1.7 + 3. * s.luck) + s.luck * 70.);
    light *= 1. + beat * (0.1 + 0.3 * low);
    let clouds_ = clouds(ray).a;
    light *= clouds_ * clouds_ * sky_clear(ray);
    if light < 0.02 || dot(ray, night.moon.xyz) > 0.99992 && night.axes[2].w > 0. { return hidden; }
    let radius = clamp(0.85 + 0.42 * log2(1. + light * 0.9), 0.85, 2.7) * max(f.size.y / 900., 0.8);
    let corner = vec2f(f32(k & 1u), f32(k >> 1u)) * 2. - 1.;
    let reach = radius + 1.;
    let place = vec4f(clip.xy + corner * reach * 2. * f.size.zw * clip.w, 0., clip.w);
    return Out(place, corner * reach, vec4f(s.colour * mix(vec3f(1.), vec3f(1.1, 0.95, 0.75), low) * light * 0.5 / (0.6 + radius * radius * 0.35), radius));
}
@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let d = length(v.at) / v.light.w;
    return vec4f(min(v.light.rgb * f.sunlight.w * exp(-d * d * 1.6), vec3f(6.)), 0.);
}
