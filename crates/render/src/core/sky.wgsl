// Everything behind the mountains: sky, sun, moon, stars, clouds and rainbow.
struct Corner { @builtin(position) clip: vec4f, @location(0) ray: vec3f }
@vertex
fn corner(@builtin(vertex_index) i: u32) -> Corner {
    let p = vec2f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1.);
    let far = f.rel_from_clip * vec4f(p, 0.001, 1.);
    return Corner(vec4f(p, 0., 1.), far.xyz / far.w);
}
fn stars(ray: vec3f) -> vec3f {
    let cells = ray * 230.;
    let cell = floor(cells);
    let luck = fract(sin(dot(cell, vec3f(12.9898, 78.233, 37.719))) * 43758.5453);
    let tint = mix(vec3f(1., 0.82, 0.66), vec3f(0.72, 0.84, 1.), fract(luck * 7919.));
    // The band of the Milky Way crosses the sky at a slant.
    let axis = normalize(vec3f(0.62, 0.34, -0.71));
    let band = exp(-square(dot(ray, axis) * 4.2));
    let clumps = noise_at(ray.xz * 0.6 + ray.y * 0.31, 0.);
    let point = step(0.9925 - band * 0.014, luck) * smoothstep(0.32, 0.05, length(fract(cells) - 0.5));
    let twinkle = 0.75 + 0.25 * sin(f.eye.w * 2.1 + luck * 900.);
    let bright = pow(fract(luck * 1313.), 6.) * 2.2 + 0.1;
    return tint * point * bright * twinkle + vec3f(0.55, 0.62, 0.85) * band * smoothstep(0.35, 0.85, clumps.x) * 0.022;
}
@fragment
fn paint(in: Corner) -> @location(0) vec4f {
    let ray = normalize(in.ray);
    let toward = dot(ray, f.sun.xyz);
    var c = gradient(ray);
    let night = smoothstep(0.75, 1., f.sun.w);
    if night > 0. { c += stars(ray) * night * smoothstep(0.02, 0.3, ray.y); }
    let cloud = clouds_smooth(ray);
    // The sun is half a degree wide, with light that spills around it.
    let disc = f.glow.rgb * (smoothstep(0.999955, 0.99998, toward) * 60. + pow(max(toward, 0.), 1600.) * 2.4);
    c = (c + disc) * cloud.a + cloud.rgb;
    if night > 0. {
        let m = dot(ray, f.caster.xyz);
        let face = smoothstep(0.99994, 0.99996, m);
        let maria = noise_at(ray.xz * 14., 0.).x;
        c += (vec3f(0.95, 0.97, 1.) * face * (0.45 + 0.75 * maria) * 2.4 + vec3f(0.5, 0.62, 0.9) * pow(max(m, 0.), 900.) * 0.06) * night * cloud.a;
    }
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
