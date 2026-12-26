// Everything behind the mountains: sky, sun, moon, stars, clouds and rainbow.
struct Corner { @builtin(position) clip: vec4f, @location(0) ray: vec3f }
@vertex
fn corner(@builtin(vertex_index) i: u32) -> Corner {
    let p = vec2f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1.);
    let far = f.rel_from_clip * vec4f(p, 0.001, 1.);
    return Corner(vec4f(p, 0., 1.), far.xyz / far.w);
}
/// The Milky Way, from a picture that was painted at the start.
fn milky(ray: vec3f) -> vec3f {
    let g = vec3f(dot(night.galaxy[0].xyz, ray), dot(night.galaxy[1].xyz, ray), dot(night.galaxy[2].xyz, ray));
    if abs(g.z) > 0.529 { return vec3f(0.); }
    let uv = vec2f(atan2(g.y, g.x) / (2. * PI) + 0.5, asin(g.z) / 1.117011 + 0.5);
    let c = textureSampleLevel(milky_map, smooth_repeat, uv, 0.).rgb;
    return c * c * 0.07 * night.axes[1].w;
}
/// The moon with its phase, and light that spills around it.
fn moon(ray: vec3f, cloud: f32) -> vec3f {
    let m = night.moon.xyz;
    let near = dot(ray, m);
    if near < 0.5 { return vec3f(0.); }
    let light = night.moon.w;
    var c = vec3f(0.55, 0.7, 1.) * (exp((near - 1.) * 5200.) * 0.16 + exp((near - 1.) * 420.) * 0.022 + exp((near - 1.) * 40.) * 0.0035) * light * mix(1.7, 1., cloud);
    if near > 0.9999 {
        // North of the moon points to the pole of the sky.
        let across = normalize(cross(m, night.axes[2].xyz));
        let up = cross(across, m);
        let q = vec2f(dot(ray, across), dot(ray, up)) / MOON;
        let r = dot(q, q);
        if r < 1.15 {
            let n = across * q.x + up * q.y - m * sqrt(max(1. - r, 0.));
            let day = smoothstep(-0.03, 0.22, dot(n, f.sun.xyz));
            let tone = textureSampleLevel(moon_map, smooth_clamp, vec2f(q.x, -q.y) * 0.5 + 0.5, 0.).x;
            let rim = 1. - smoothstep(0.94, 1.06, sqrt(r));
            // Light from the earth shows the rest of it.
            c += (vec3f(1., 0.97, 0.9) * tone * tone * day * 0.62 + vec3f(0.5, 0.65, 1.) * tone * 0.004) * rim;
        }
    }
    return c * cloud * night.axes[2].w * smoothstep(-0.02, 0.06, m.y);
}
@fragment
fn paint(in: Corner) -> @location(0) vec4f {
    let ray = normalize(in.ray);
    let toward = dot(ray, f.sun.xyz);
    var c = gradient(ray);
    let dark = night.galaxy[2].w;
    if dark > 0. {
        // Towns light the air above them.
        c += vec3f(1., 0.66, 0.38) * night.galaxy[0].w * (exp(-max(ray.y, 0.) * 5.) * 0.006 + 0.0005);
        c += milky(ray) * smoothstep(0., 0.16, ray.y);
    }
    let cloud = clouds_smooth(ray);
    // The sun is half a degree wide, with light that spills around it.
    let disc = f.glow.rgb * (smoothstep(0.999955, 0.99998, toward) * 60. + pow(max(toward, 0.), 1600.) * 2.4);
    c = (c + disc) * cloud.a + cloud.rgb;
    if night.axes[2].w > 0. { c += moon(ray, cloud.a); }
    // At sunrise warm light crosses the low cloud layer, leaving the
    // upper sky and the blue light reaching the snow cool.
    let dawn = smoothstep(0., 0.09, f.sun.y) * (1. - smoothstep(0.12, 0.34, f.sun.y));
    let glow = dawn * (1. - smoothstep(0.04, 0.44, ray.y)) * (1. - f.top.w * f.top.w);
    c *= mix(vec3f(1.), vec3f(1.36, 0.91, 0.49), glow * max(toward, 0.));
    // A flash lights the clouds from within.
    c += vec3f(0.6, 0.68, 0.9) * f.above.w * (1. - cloud.a) * (0.4 + 0.6 * noise_at(ray.xz * 0.4 + 0.3, 2.).x);
    // A rainbow stands opposite the sun, red outside and violet inside.
    if f.edge.w > 0. {
        let away = -toward;
        let ring = max(1. - abs(away - vec3f(0.7405, 0.7475, 0.7555)) / vec3f(0.0075, 0.007, 0.0075), vec3f(0.));
        let second = max(1. - abs(away - vec3f(0.634, 0.625, 0.6155)) / vec3f(0.012, 0.011, 0.012), vec3f(0.));
        c += (ring * vec3f(1., 0.85, 1.) + second * vec3f(0.22, 0.187, 0.22) + smoothstep(0.75, 0.8, away) * 0.05) * f.edge.w * 0.2;
    }
    // Below the horizon the sky meets the haze.
    c = mix(air_colour(vec3f(ray.x, 0., ray.z)), c, smoothstep(-0.015, 0.03, ray.y));
    // Fog and cloud on the hillsides hide the sky as well.
    let clear = clearness(ray * 24000.);
    let thick = saturate1((f.air.y - 0.00005) * 900. + f.deck.z * 20.);
    c = mix(c, mix(air_colour(ray), c, clear), thick);
    return vec4f(exposed(c * (1. - f.below.w * 0.95)), 1.);
}
