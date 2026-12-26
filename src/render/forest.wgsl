// A fixed grid of potential trees moves in whole-cell increments. Hashing
// absolute cell coordinates keeps the silhouettes pinned to the landscape.
struct Pine {
    @builtin(position) clip:vec4f,
    @location(0) local:vec2f,
    @location(1) tint:vec3f,
    @location(2) seed:f32,
}
@vertex fn pine_vertex(@builtin(vertex_index) vertex:u32,@builtin(instance_index) i:u32)->Pine{
    let side=u32(f.mode.y);
    let cell=vec2f(vec2u(i%side,i/side))-f.mode.y*0.5+floor(f.eye.xz/7.);
    let luck=hash3(cell);
    let centre=(cell+luck.xy)*7.;
    let at=uv(centre);
    let land=textureSampleLevel(earth,linear_clamp,at,0.);
    let lights=textureSampleLevel(slope,linear_clamp,at,0.);
    let root=vec3f(centre.x,land.x,centre.y);
    let delta=root-f.eye.xyz;
    let d=length(delta);
    let fade=(1.-smoothstep(465.,655.,d))*(1.-smoothstep(590.,740.,root.y));
    let tree=land.y>0.54+0.30*luck.z && land.b<0.22 && all(at>=vec2f(0.))&&all(at<=vec2f(1.));
    if !tree || fade<0.02 {return Pine(vec4f(2.,2.,2.,1.),vec2f(0.),vec3f(0.),0.);}
    let height=(8.+luck.z*13.)*fade;
    let right=vec2f(-delta.z,delta.x)/max(length(delta.xz),0.001);
    let corner=vec2f(f32(vertex&1u)*2.-1.,f32(vertex>>1u));
    let across=right*corner.x*(0.13+0.10*luck.x)*height;
    let pos=delta+vec3f(across.x,corner.y*height-1.35,across.y);
    let ridge=select(lights.a,lights.b,f.sunlight.x>0.)*1.570796;
    let vis=smoothstep(-0.06,0.09,asin(f.sunlight.y)-ridge);
    let snow=smoothstep(-45.,55.,land.x-f.climate.z);
    let base=mix(vec3f(0.046,0.14,0.115)+vec3f(0.07,0.104,0.026)*vis,vec3f(0.58,0.69,0.76),snow);
    let tint=base*(0.58+0.65*luck.x)*(0.23+0.77*f.sunlight.w);
    return Pine(f.vp*vec4f(pos,1.),corner,aerial(tint,delta/max(d,0.01),d,root.y),luck.y);
}
@fragment fn pine_pixel(p:Pine)->@location(0) vec4f{
    let x=p.local.x;
    let y=p.local.y;
    let layer=fract(y*8.5+p.seed*2.);
    let tooth=fract(y*53.+p.seed*23.+x*2.);
    let radius=(1.-y)*(0.87+0.28*tooth-0.46*layer);
    if abs(x)>max(radius*smoothstep(0.09,0.21,y),0.034){discard;}
    let factor=0.61+y*0.59+0.22*layer+0.11*tooth+x*0.28;
    return vec4f(p.tint*factor,1.);
}
