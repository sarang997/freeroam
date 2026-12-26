// Distribute fractured boulders in clusters on scree, exposed slopes and
// alluvial banks. One indexed icosahedron is deformed per active cell.
struct Stone {
    @builtin(position) clip:vec4f,
    @location(0) pos:vec3f,
    @location(1) smoothNormal:vec3f,
    @location(2) lighting:vec3f,
}
const BOULDER_SPACING=5.;
fn boulderChance(land:vec4f,tilt:f32,group:f32)->f32{
    let bank=smoothstep(0.02,0.24,land.b)*(1.-smoothstep(0.46,0.92,land.b));
    let rock=smoothstep(0.21,0.69,tilt)*(1.-smoothstep(0.21,0.98,land.g));
    return (0.58*rock+0.93*bank)*smoothstep(0.24,0.63,group);
}
@vertex fn stone_vertex(@location(0) point:vec3f,@builtin(vertex_index) vertex:u32,@builtin(instance_index) i:u32)->Stone{
    var out:Stone;
    out.clip=vec4f(2.,2.,2.,1.);
    let cell=vec2f(vec2u(i%112u,i/112u))-56.+floor(f.eye.xz/BOULDER_SPACING);
    let h=hash3(cell+220.2);
    let centre=(cell+0.13+0.74*h.xz)*BOULDER_SPACING;
    let at=uv(centre);
    let land=textureSampleLevel(earth,linear_clamp,at,0.);
    if offscreen(centre,land.x,8.) || abs(f.eye.y-land.x)>273. {return out;}
    let lights=textureSampleLevel(slope,linear_clamp,at,0.);
    let group=textureSampleLevel(noise,repeat_noise,centre/225.,1.).r;
    if h.y>boulderChance(land,length(lights.rg*2.-1.),group) || any(at<vec2f(0.)) || any(at>vec2f(1.)){return out;}
    let root=vec3f(centre.x,land.x+relief(centre,land,lights),centre.y);
    let delta=root-f.eye.xyz;
    let fade=1.-smoothstep(150.,270.,length(delta));
    if fade<0.04 {return out;}
    let shape=hash3(cell-302.9);
    let radius=(0.59+shape.z*shape.z*2.65)*fade;
    let q=point+(hash3(cell+f32(vertex)*2.7)-0.5)*0.22;
    let rot=vec2f(cos(shape.x*6.283185),sin(shape.x*6.283185));
    let v=vec3f(dot(q.xz,rot),q.y,dot(q.xz,vec2f(-rot.y,rot.x)));
    let stretch=vec3f(1.12,0.46+shape.y*0.45,0.86);
    let offset=radius*v*stretch;
    out.clip=f.vp*vec4f(delta+offset,1.);
    out.pos=delta+offset;
    out.smoothNormal=v/stretch;
    out.lighting=vec3f(solarVisibility(lights),0.78+0.4*shape.x,v.y);
    return out;
}
@fragment fn stone_pixel(s:Stone)->@location(0) vec4f{
    let delta=s.pos;
    let p=delta+f.eye.xyz;
    let wall=textureSample(cliff,repeat_noise,vec2f(p.x+p.z*0.44,-p.y)/3.5);
    let top=textureSample(granite,repeat_noise,p.xz/3.8);
    let scan=mix(wall,top,smoothstep(0.12,0.72,s.smoothNormal.y));
    let flat=normalize(cross(dpdy(delta),dpdx(delta)));
    let normal=normalize(mix(faceForward(flat,delta,flat),normalize(s.smoothNormal),0.54)
        +vec3f(scan.r-0.5,0.,scan.g-0.5)*0.84);
    let sun=s.lighting.x*cloudShade(p.xz)*shadeAt(p);
    let snow=smoothstep(-20.,37.,p.y-f.climate.z)*smoothstep(0.48,0.84,normal.y);
    let albedo=mix(vec3f(0.31,0.296,0.272)*s.lighting.y,vec3f(0.9,0.93,0.98),snow);
    let fill=vec3f(0.44,0.56,0.69)*(0.2+0.8*f.sunlight.w);
    let light=fill+sunColour()*sun*max(0.,dot(normal,f.sunlight.xyz));
    let shade=(0.21+scan.b*1.48)*(0.5+0.5*smoothstep(-0.49,0.5,s.lighting.z));
    return vec4f(aerial(develop(albedo*light*shade),normalize(delta),length(delta),p.y),1.);
}
