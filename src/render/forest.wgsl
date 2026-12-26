// World-aligned candidate cells. High elevations and sparse cover thin the
// stands stochastically rather than ending the canopy at one height.
struct Pine {
    @builtin(position) clip:vec4f,
    @location(0) st:vec2f,
    @location(1) tint:vec3f,
    @location(2) illumination:vec4f,
    @location(3) mist:vec3f,
    @location(4) shade:vec3f,
}
fn pineSpacing()->f32 {return 6.3;}
fn coverage(land:vec4f,y:f32)->f32 {
    return smoothstep(0.46,0.97,land.g)*(1.-smoothstep(586.,745.,y))*(1.-smoothstep(0.025,0.23,land.b));
}
struct Tree {
    root:vec3f, shape:vec3f, height:f32, snow:f32, vis:f32, tint:f32,
}
fn crownUv(corner:vec2f,seed:f32)->vec2f {
    return vec2f((corner.x+min(3.,floor(seed*4.)))*0.25,1.-corner.y);
}
fn plant(i:u32,casting:bool)->Tree{
    let side=u32(f.mode.y);
    let cell=vec2f(vec2u(i%side,i/side))-f.mode.y*0.5+floor(f.eye.xz/pineSpacing());
    let luck=hash3(cell);
    let centre=(cell+0.09+luck.xy*0.82)*pineSpacing();
    let at=uv(centre);
    let land=textureSampleLevel(earth,linear_clamp,at,0.);
    var out:Tree;
    if luck.z>=coverage(land,land.x) || any(at<vec2f(0.)) || any(at>vec2f(1.)){return out;}
    let lights=textureSampleLevel(slope,linear_clamp,at,0.);
    if casting {
        let q=lightSpace(vec3f(centre.x,land.x,centre.y));
        if any(abs(q.xy)>vec2f(1.042)){return out;}
    } else if offscreen(centre,land.x,28.){return out;}
    let stand=textureSampleLevel(noise,repeat_noise,centre/420.,1.).r;
    if luck.z>smoothstep(0.16,0.535,stand+0.09) {return out;}
    let root=vec3f(centre.x,land.x+relief(centre,land,lights),centre.y);
    let delta=root-f.eye.xyz;
    let d=length(delta);
    let end=1080.+luck.x*282.;
    let fade=1.-smoothstep(end-442.,end,d);
    if fade<0.05 {return out;}
    let shape=hash3(cell+131.4);
    let height=(6.+shape.x*14.)*fade*(0.77+0.38*stand);
    return Tree(root,shape,height,smoothstep(-35.,60.,land.x-f.climate.z),solarVisibility(lights),luck.x);
}
@vertex fn pine_vertex(@builtin(vertex_index) vertex:u32,@builtin(instance_index) i:u32)->Pine{
    let tree=plant(i,false);
    var out:Pine;
    out.clip=vec4f(2.,2.,2.,1.);
    if tree.height==0. {return out;}
    let root=tree.root;
    let centre=root.xz;
    let shape=tree.shape;
    let delta=root-f.eye.xyz;
    let d=length(delta);
    let height=tree.height;
    let right=vec2f(-delta.z,delta.x)/max(length(delta.xz),0.001);
    let corner=vec2f(f32(vertex&1u),f32(vertex>>1u));
    let lean=sin(f.climate.w*1.5+centre.x*0.16+centre.y*0.22)*0.013;
    let across=right*(corner.x-0.5)*0.55*height;
    let offset=vec3f(across.x+lean*corner.y*height,corner.y*height-1.35,across.y);
    let facing=normalize(delta);
    out.clip=f.vp*vec4f(delta+offset,1.);
    out.st=crownUv(corner,shape.z);
    let vis=tree.vis*cloudShade(centre);
    let snow=tree.snow;
    let green=mix(vec3f(0.082,0.136,0.105),vec3f(0.162,0.226,0.108),shape.y*shape.y);
    out.tint=green*(0.81+0.28*tree.tint);
    out.illumination=vec4f(right.x*f.sunlight.x,-dot(facing,f.sunlight.xyz),vis,snow);
    out.mist=aerial(vec3f(0.),facing,d,root.y);
    out.shade=aerial(vec3f(1.),facing,d,root.y)-out.mist;
    return out;
}
@fragment fn pine_pixel(p:Pine)->@location(0) vec4f{
    let packed=textureSample(crowns,linear_clamp,p.st);
    if packed.a<0.37 {discard;}
    let crown=packed.rgb/max(0.37,packed.a);
    let x=fract(p.st.x*4.)*2.-1.;
    let light=p.illumination;
    let side=clamp(x*1.24+0.42*(crown.g-0.5),-1.,1.);
    let diffuse=max(0.,0.38*f.sunlight.y+side*light.x+light.y*0.56);
    let rim=pow(max(0.,-light.y),4.)*abs(side);
    let snow=smoothstep(0.53,0.96,crown.b+light.w*0.38)*light.w;
    let base=mix(p.tint,vec3f(0.53,0.585,0.65),snow);
    let fill=vec3f(0.52,0.62,0.68)*(0.22+f.sunlight.w*0.78);
    let key=sunColour()*light.z*(1.27*diffuse+rim+0.14);
    let occlusion=(0.38+crown.r*1.10)*(1.31-0.67*p.st.y);
    return vec4f(p.mist+p.shade*develop(base*(fill+key)*occlusion),1.);
}
