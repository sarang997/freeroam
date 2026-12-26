@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) c: vec4f, @location(4) material: u32, @builtin(instance_index) i: u32) -> Wall {
    let d = drawn(i);
    let ahead = unpack2x16snorm(d.it.a);
    let stretch = vec2f(f32(d.it.c & 4095u), f32((d.it.c >> 12u) & 4095u)) / 256.;
    var q = vec3f(p.xy * stretch, p.z);
    q.z -= q.y * f32(d.it.c >> 24u) / 1000.;
    // Its front looks along `ahead`, and its left is that turned to the side.
    let turned = vec3f(q.x * ahead.y + q.z * ahead.x, q.y, -q.x * ahead.x + q.z * ahead.y);
    let m = vec3f(n.x * ahead.y + n.z * ahead.x, n.y, -n.x * ahead.x + n.z * ahead.y);
    let rel = d.rel + turned;
    let paint = unpack4x8unorm(d.it.b);
    // Units stand off the ground, so splashes do not reach them.
    return Wall(f.clip_from_rel * vec4f(rel, 1.), rel, m, uv, vec4f(c.rgb * mix(vec3f(1.), paint.rgb, c.a), n.w), 3., material, vec3f(d.fade, paint.a, 0.));
}
@fragment fn whole(v: Wall) -> @location(0) vec4f {
    if faded(v.look.x, v.clip.xy) { discard; }
    return paint_wall(v, false, true);
}
@fragment fn fence(v: Wall) -> @location(0) vec4f {
    if faded(v.look.x, v.clip.xy) { discard; }
    return paint_wall(v, true, false);
}
