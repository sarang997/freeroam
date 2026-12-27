struct Being { place: vec4f, beat: vec4f, coat: vec4f, form: vec4f, turn: vec4f }
struct Limb { joint: vec4f, gait: vec4f }
@group(1) @binding(0) var<storage, read> beings: array<Being>;
@group(1) @binding(1) var<storage, read> limbs: array<Limb>;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) normal: vec3f,
    @location(2) tint: vec4f,
    @location(3) own: vec3f,
    @location(4) finish: vec2f,
    @location(5) @interpolate(flat) being: u32,
}

fn spun(q: vec4f, v: vec3f) -> vec3f { return v + 2. * cross(q.xyz, cross(q.xyz, v) + v * q.w); }

/// Shapes from this number on are stones.
const STONES = 13.;

@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) tint: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Out {
    let b = beings[i];
    let bytes = vec4u(material & 255u, (material >> 8u) & 255u, (material >> 16u) & 255u, material >> 24u);
    let extra = u32(i32(round(n.w * 127.)) & 255);
    let fine = n.xyz + (vec3f(f32(extra & 7u) - 3.5, f32((extra >> 3u) & 7u) - 3.5, (f32(extra >> 6u) - 1.5) * 2.) / 8.) / 127.;
    var q = p;
    var normal = fine;
    if b.form.w >= STONES {
        q = spun(b.turn, p * vec3f(1., b.form.y, 1.)) * b.form.x;
        normal = normalize(spun(b.turn, fine));
    } else {
        let limb = limbs[u32(b.form.w) * 8u + bytes.w];
        let joint = limb.joint;
        let gait = limb.gait;
        let step_at = b.beat.x;
        let stride = b.beat.y;
        let graze = b.beat.z;
        let hurry = b.beat.w;
        let seed = b.form.z;
        let time = f.eye.w;
        if gait.x > 0.001 {
            // A foot on the ground moves back evenly, as the ground does. One in the air swings forward and is lifted.
            let cycle = step_at + joint.w;
            let wave = sin(cycle);
            let ground = asin(clamp(wave, -0.9999, 0.9999)) * 0.63662;
            let reach = select(ground, wave, cos(cycle) > 0.) * gait.x * stride;
            let fold = max(cos(cycle), 0.) * gait.y * stride * (hurry * 0.5 + 1.);
            let shin = smoothstep(-0.035, 0.035, joint.z - p.y) * fold;
            let below = p.y - joint.z;
            let behind = p.z - joint.y;
            q.y = joint.z + below * cos(shin) + behind * sin(shin);
            q.z = joint.y + behind * cos(shin) + below * sin(shin);
            q.z += (joint.x - q.y) * reach;
        } else {
            if gait.z > 0.5 {
                // Necks bend along their length, and heads look around.
                let up = p.y - joint.x;
                let on = p.z - joint.y;
                let share = clamp(length(vec2f(up, on)) / max(joint.z, 0.05), 0., 1.);
                let idle = sin(time * 0.7 + seed * 40.) * 0.05 + sin(step_at * 2.) * stride * 0.05;
                let nod = share * (graze * 1.32 + idle - hurry * 0.16);
                let gaze = share * sin(time * 0.33 + seed * 71.) * 0.3 * (1. - graze);
                q.y = joint.x + up * cos(nod) - on * sin(nod);
                q.z = joint.y + on * cos(nod) + up * sin(nod);
                q.x += (q.z - joint.y) * sin(gaze);
                normal = vec3f(fine.x, fine.y * cos(nod) - fine.z * sin(nod), fine.z * cos(nod) + fine.y * sin(nod));
            }
            if gait.w > 0.5 {
                q.x += (sin(time * 2.1 + seed * 53.) * 0.24 + sin(time * 0.6 + seed * 31.) * 0.14) * (abs(p.y - joint.x) + abs(p.z - joint.y));
            }
            q.y += sin(step_at * 2.) * 0.011 * stride + abs(sin(step_at)) * hurry * 0.05;
        }
        // The ground rises under it.
        q.y += q.z * b.form.y;
        q *= b.form.x;
        let s = sin(b.place.w);
        let c = cos(b.place.w);
        q = vec3f(q.x * c + q.z * s, q.y, q.z * c - q.x * s);
        normal = normalize(vec3f(normal.x * c + normal.z * s, normal.y, normal.z * c - normal.x * s));
    }
    let rel = b.place.xyz + q;
    return Out(f.clip_from_rel * vec4f(rel, 1.), rel, normal, tint, p, vec2f(f32(bytes.x) / 255., f32(bytes.z)), i);
}

@fragment fn fragment(v: Out) -> @location(0) vec4f {
    let b = beings[v.being];
    // Whoever comes or goes far away does so pixel by pixel.
    if b.turn.w < 0. && dither(v.clip.xy) >= -b.turn.w - 1. { discard; }
    var albedo: vec3f;
    var rough = clamp(v.finish.x, 0.3, 1.);
    var soak = 0.5;
    if b.form.w >= STONES {
        let at = v.own.xz * 0.37 + v.own.y * vec2f(0.23, -0.31) + b.form.z;
        let grain = noise(at);
        let broad = noise(at * 0.27);
        albedo = b.coat.rgb * (0.55 + 0.55 * grain.x + 0.3 * (broad.y - 0.5)) * (0.8 + 0.4 * grain.w);
        rough = 0.93;
        soak = 0.8;
    } else {
        let at = v.own.xz * 0.29 + v.own.y * vec2f(0.21, 0.33) + b.form.z * vec2f(3.7, 1.9);
        let blot = smoothstep(0.52, 0.6, noise(at * 0.45).x) * b.coat.w;
        let worn = 0.87 + 0.26 * noise(at * 2.3).y;
        let hue = mix(b.coat.rgb, vec3f(0.62, 0.58, 0.5), blot) * worn;
        albedo = pow(v.tint.rgb, vec3f(2.2)) * select(vec3f(1.), hue, v.finish.y > 0.5);
    }
    var s = surface(v.rel, normalize(v.normal), albedo, rough);
    s.open = v.tint.a;
    if f.ground.x > 0. { s = soaked(s, f.ground.x, soak); }
    return finish(lit(s), v.rel);
}
