@group(1) @binding(0) var shadow: texture_depth_2d;
@group(1) @binding(1) var shadowFilter: sampler_comparison;
fn lightSpace(p:vec3f)->vec3f{
    let up=vec3f(-f.sunlight.y,f.sunlight.x,0.);
    let o=vec3f(f.eye.x,min(650.,f.eye.y),f.eye.z);
    // Snap the projection to shadow texel centres for stable movement.
    let anchor=round(vec2f(o.z,dot(o,up))/0.75)*0.75;
    let xy=(vec2f(p.z,dot(p,up))-anchor)/768.;
    return vec3f(xy,0.5-dot(p-o,f.sunlight.xyz)/4096.);
}
fn shadeAt(p:vec3f)->f32 {
    if f.mode.w<0.5 || f.sunlight.y<=0. || f.mode.x!=0. {return 1.;}
    let q=lightSpace(p);
    let edge=max(abs(q.x),abs(q.y));
    if edge>=1. || abs(q.z-0.5)>=0.49 {return 1.;}
    let st=q.xy*vec2f(0.5,-0.5)+0.5;
    let lit=textureSampleCompareLevel(shadow,shadowFilter,st,q.z-0.00032);
    return 1.-0.82*(1.-lit)*(1.-smoothstep(0.78,1.,edge));
}
struct Caster {
    @builtin(position) clip:vec4f,
    @location(0) st:vec2f,
}
@vertex fn shadow_vertex(@builtin(vertex_index) vertex:u32,@builtin(instance_index) i:u32)->Caster{
    let tree=plant(i,true);
    if tree.height==0. {return Caster(vec4f(2.,2.,2.,1.),vec2f(0.));}
    let corner=vec2f(f32(vertex&1u),f32(vertex>>1u));
    // Tip the source card towards the sun overhead, preserving crown width.
    let lift=(corner.y*tree.height-1.35);
    let p=tree.root+vec3f(-f.sunlight.y*lift*0.39,lift*(0.7+abs(f.sunlight.x)*0.3),(corner.x-0.5)*tree.height*0.55);
    return Caster(vec4f(lightSpace(p),1.),crownUv(corner,tree.shape.z));
}
@fragment fn shadow_pixel(p:Caster){
    if textureSample(crowns,linear_clamp,p.st).a<0.37 {discard;}
}
