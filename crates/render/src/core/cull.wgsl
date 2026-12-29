// Chooses what is worth drawing, and how finely, for the picture and for each shadow map.
struct Instance { at: vec3f, what: u32, scale: f32, a: u32, b: u32, c: u32 }
struct Group { first: u32, count: u32, views: u32, pad: u32 }
struct Family {
    centre: f32,          // height of the middle above the foot, at scale 1
    radius: f32,
    first: u32,           // of its levels
    levels: u32,
    until: vec4f,         // metres at scale 1 at which each level ends. The last one fades to nothing
    shadow: vec4f,        // level that casts in each map, or −1
}
struct Args { indices: u32, count: atomic<u32>, first_index: u32, base: i32, first: u32 }
struct Setup { planes: array<array<vec4f, 5>, 4>, reach: f32, levels: u32, transition: vec2f, near: vec2f, far: vec2f, last: vec2f, odd: vec2f }
@group(0) @binding(0) var<uniform> setup: Setup;
@group(0) @binding(1) var<storage, read> groups: array<Group>;
@group(0) @binding(2) var<storage, read> field: array<Instance>;
@group(0) @binding(3) var<storage, read> corners: array<vec4f>;
@group(0) @binding(4) var<storage, read> families: array<Family>;
@group(0) @binding(5) var<storage, read_write> args: array<Args>;
@group(0) @binding(6) var<storage, read_write> chosen: array<vec2u>;

fn put(view: u32, level: u32, what: u32, fade: f32) {
    let k = view * setup.levels + level;
    let n = atomicAdd(&args[k].count, 1u);
    chosen[args[k].first + n] = vec2u(what, bitcast<u32>(fade));
}
@compute @workgroup_size(64)
fn choose(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) k: u32) {
    let g = groups[id.x];
    if k >= g.count { return; }
    let i = g.first + k;
    let it = field[i];
    let fam = families[it.what & 0xfffu];
    let foot = it.at + corners[it.what >> 12u].xyz;
    let middle = foot + vec3f(0., fam.centre * it.scale, 0.);
    let radius = fam.radius * it.scale;
    // Smaller ones change sooner, so that every size looks equally fine.
    let away = length(middle) / (it.scale * setup.reach);
    let yields = f32(it.what & 0xfffu) < setup.odd.x;
    for (var view = 0u; view < 4u; view++) {
        if (g.views & (1u << view)) == 0u { continue; }
        var seen = true;
        for (var p = 0; p < 5; p++) {
            let plane = setup.planes[view][p];
            seen = seen && dot(plane.xyz, middle) + plane.w > -radius;
        }
        if !seen { continue; }
        if view > 0u {
            let level = i32(fam.shadow[view - 1u]);
            if yields && length(foot) < setup.odd.y { continue; }
            if level >= 0 && away < fam.until[fam.levels - 1u] { put(view, fam.first + u32(level), i, 1.); }
            continue;
        }
        // How much of it is there at all. It comes in where another field gives way, and goes where the land ends.
        let far = length(foot);
        let come = select(1., smoothstep(setup.near.x, setup.near.y, far), yields);
        var there = corners[it.what >> 12u].w * (1. - smoothstep(setup.far.x, setup.far.y, far));
        if setup.last.y > 0. {
            // Every tree has a distance of its own at which it is gone, so that woods thin out and never end at a line.
            let luck = fract(bitcast<f32>(it.c) * 61.7);
            let last = mix(setup.last.x, setup.last.y, luck) * min(1., 0.5 + it.scale * 0.05);
            there *= 1. - smoothstep(last * 0.8, last, far);
        }
        if there <= 0. || come <= 0. { continue; }
        if there < 1. || come < 1. {
            // What comes in takes exactly the pixels that the other field leaves.
            let fade = select(there * come, -come, there >= 1.);
            var l = 0u;
            while l + 1u < fam.levels && away >= fam.until[l] { l++; }
            if away < fam.until[l] { put(0u, fam.first + l, i, fade); }
            continue;
        }
        // Only the near plant field opts in. Stagger trees with a stable
        // seed instead of changing the distance with the frame number.
        var distance_lod = away;
        let plant = setup.transition.y > 0. && fam.levels == 3u;
        if plant {
            distance_lod *= 1. + setup.transition.y * (2. * fract(bitcast<f32>(it.c) * 37.1) - 1.);
        }
        var from_ = 0.;
        for (var l = 0u; l < fam.levels; l++) {
            let end = fam.until[l];
            let blend = select(0.12, setup.transition.x, plant && l + 1u < fam.levels);
            let band = end * (1. - blend);
            if distance_lod < end && (l == 0u || distance_lod >= from_) {
                var fade = 1.;
                // In the last stretch the next level comes in while this one goes.
                let t = clamp((distance_lod - band) / (end - band), 0., 1.);
                let gone = min(0.9999, select(t, t * t * (3. - 2. * t), plant));
                if gone > 0. { fade = gone - 1.; }
                put(0u, fam.first + l, i, fade);
                if gone > 0. && l + 1u < fam.levels { put(0u, fam.first + l + 1u, i, gone); }
                break;
            }
            from_ = end;
        }
    }
}
