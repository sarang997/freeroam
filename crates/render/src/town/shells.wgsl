struct Place { corner: vec4f, span: vec4f }
@group(2) @binding(0) var<storage, read> houses: array<vec4f>;
@group(2) @binding(1) var<storage, read> places: array<Place>;

@vertex fn vertex(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) uv: vec2f, @location(3) c: vec4f, @location(4) material: u32, @builtin(instance_index) slot: u32) -> Wall {
    let place = places[slot];
    let house = houses[slot * 256u + ((material >> 8u) & 255u)];
    let rel = place.corner.xyz + p;
    let away = length(place.corner.xyz + house.xyz);
    let come = smoothstep(place.span.x, place.span.y, away);
    let gone = smoothstep(place.span.z, place.span.w, away);
    // It takes exactly the pixels that the finer or the coarser one leaves.
    var fade = 1.;
    if come < 1. { fade = -come; } else if gone > 0. { fade = 1. - gone; }
    if place.corner.w < 1. && fade == 1. { fade = place.corner.w; }
    var clip = f.clip_from_rel * vec4f(rel, 1.);
    if come <= 0. || gone >= 1. { clip = vec4f(0., 0., -1., 1.); }
    return Wall(clip, rel, n.xyz, uv, vec4f(c.rgb, n.w), p.y - house.y, material, vec3f(fade, c.a, house.w));
}
fn missing(fade: f32, pixel: vec2f) -> bool {
    let d = dither(pixel);
    return fade != 1. && select(d < 1. + fade, d >= fade, fade >= 0.);
}
@fragment fn whole(v: Wall) -> @location(0) vec4f { return paint_wall(v, false, false); }
@fragment fn mixed(v: Wall) -> @location(0) vec4f {
    if missing(v.look.x, v.clip.xy) { discard; }
    return paint_wall(v, false, false);
}
@fragment fn fence(v: Wall) -> @location(0) vec4f {
    if missing(v.look.x, v.clip.xy) { discard; }
    return paint_wall(v, true, false);
}
