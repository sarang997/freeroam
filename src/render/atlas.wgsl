// Filter the survey once at upload. Neighbouring mip levels are disjoint
// subresources. Normal XZ is reconstructed and normalized at draw time.
@group(0) @binding(0) var earth: texture_2d<f32>;
@group(0) @binding(1) var slopes: texture_2d<f32>;
@group(0) @binding(2) var filtered_earth: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var filtered_slopes: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var linear_clamp: sampler;
@compute @workgroup_size(8,8)
fn reduce(@builtin(global_invocation_id) index:vec3u){
    let dims=textureDimensions(filtered_earth);
    if any(index.xy>=dims){return;}
    let st=(vec2f(index.xy)+0.5)/vec2f(dims);
    textureStore(filtered_earth,index.xy,textureSampleLevel(earth,linear_clamp,st,0.));
    textureStore(filtered_slopes,index.xy,textureSampleLevel(slopes,linear_clamp,st,0.));
}
