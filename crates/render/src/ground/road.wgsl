// Shared by ground sheets and bridge decks. All distances are in metres.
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
    let grain = noise(w.xz);
    var o = s;
    // Traffic has pressed the edges of the verge flat, and dust lies there.
    let verge = smoothstep(1.7, 0.1, r.z + (m.y - 0.5) * 1.2);
    let dust = vec3f(0.225, 0.19, 0.145) * (0.72 + 0.56 * grain.w) * (0.85 + 0.3 * n.x);
    o.albedo = mix(o.albedo, dust, verge * 0.6);
    o.normal = normalize(mix(o.normal, o.face, verge * 0.45));
    if kind > 3u {
        // Ruts on an unsealed road.
        let track = abs(r.x + (n.x - 0.5) * 0.42) - 0.8 + (m.y - 0.5) * 0.13;
        let rut = line(track, 0.14 + m.x * 0.19, max(pixel, 0.17));
        let inside = smoothstep(0.3, -0.35, r.z + (m.x - 0.5) * 0.7);
        let loose = (m.z - 0.5) * 0.54 + (grain.z - 0.5) * 0.65;
        let pressed = rut * smoothstep(0.12, 0.65, n.y + (grain.y - 0.5) * 0.4);
        o.albedo = mix(o.albedo, dust * (0.64 + 0.57 * m.y + loose * 0.56 - 0.37 * pressed), inside * 0.8);
        o.normal = normalize(o.normal + vec3f(grain.x - 0.5, 0., grain.y - 0.5) * inside * 0.33);
        return o;
    }
    // Vary maintenance over whole stretches. Hill roads lose more of
    // their edge than divided roads. Keep the near_fragment bound in sync.
    let stretch = noise(w.xz / 256.);
    let age = select(0.22, select(0.63, 0.94, kind == 3u), kind >= 2u);
    let worn = age * (0.36 + 0.64 * smoothstep(0.29, 0.67, stretch.x));
    let ragged = (m.y - 0.5) * 0.34 + (grain.y - 0.5) * 0.1
        + worn * smoothstep(0.4, 0.8, m.x + (grain.x - 0.5) * 0.4) * 0.27;
    let soft = max(pixel, 0.02);
    let paved = smoothstep(soft, -soft, r.z + ragged + 0.05);
    if paved <= 0. { return o; }
    // Tarmac: bleached by the sun, polished and darkened where wheels run, patched here and there.
    let lane = select(1.95, 1.55, kind == 3u);
    let wheel = exp(-square((abs(abs(r.x) - lane) - 0.8) / 0.34));
    // Patches of fresh seal and hairline cracks interrupt older aggregate.
    let repair = noise(w.xz / 64. + 0.37);
    let seam = repair.z + (m.y - 0.5) * 0.16 + (grain.x - 0.5) * 0.075;
    let patch_ = smoothstep(0.69, 0.75, seam) * smoothstep(0.33, 0.61, n.x) * worn;
    let cracks = abs(noise(w.xz / 16. + 0.11).y - 0.5);
    let crack = (1. - smoothstep(0., 0.048, cracks)) * smoothstep(0.43, 0.64, n.y)
        * (1. - smoothstep(16., 55., far)) * worn;
    let salt = (m.z - 0.5) * 0.43 + (grain.x - 0.5) * 0.33 + (n.y - 0.5) * 0.6;
    var tar = vec3f(0.095, 0.092, 0.089) * (0.79 + 0.42 * n.x) * (0.8 + 0.4 * grain.w);
    tar *= (1. + worn * (0.18 + salt)) * (1. - 0.22 * wheel) * (1. - crack * 0.78);
    tar = mix(tar, vec3f(0.054, 0.052, 0.048) * (0.8 + 0.4 * grain.y), patch_);
    let shoulder = smoothstep(-0.62 - worn * 0.75, 0.08, r.z + (n.y - 0.5) * 0.9 + ragged);
    tar = mix(tar, dust * 0.89, (0.43 + worn * 0.38) * shoulder + 0.04);
    if !bare {
        let wear = smoothstep(0.15, 0.45, m.x * 0.56 + grain.x * 0.44 - 0.22 * worn)
            * (1. - 0.9 * patch_) * (1. - 0.54 * shoulder * worn);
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
    o.rough = mix(o.rough, mix(0.86 - 0.095 * wheel + 0.065 * shoulder, 0.96, patch_), paved);
    o.open = mix(o.open, 1., paved * 0.8);
    return o;
}
