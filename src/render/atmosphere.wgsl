// Coordinate convention: Y up, -Z north. Positions reach the projection in
// camera-relative space. The output is display-encoded (unorm, not sRGB).
struct Frame {
    vp: mat4x4f,
    inverse_vp: mat4x4f,
    eye: vec4f,      // xyz, altitude above highest summit
    bounds: vec4f,   // map origin and extent
    sunlight: vec4f, // direction, daylight
    climate: vec4f,  // haze, clouds, snow line in map metres, wind time
    lod: vec4f,      // morph start, end, detail, cells
    mode: vec4f,     // view mode, tree grid width, valley fog amount, trees enabled
}
@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var earth: texture_2d<f32>;
@group(0) @binding(2) var slope: texture_2d<f32>;
@group(0) @binding(3) var noise: texture_2d<f32>;
@group(0) @binding(4) var linear_clamp: sampler;
@group(0) @binding(5) var repeat_noise: sampler;

fn uv(p:vec2f)->vec2f {
    return ((p-f.bounds.xy)/16.+0.5)/vec2f(textureDimensions(earth));
}
fn turbulence(p:vec2f)->vec4f {
    return textureSample(noise,repeat_noise,p);
}
fn dusk()->f32{return 1.-smoothstep(0.,0.52,abs(f.sunlight.y));}
fn horizon(ray:vec3f)->vec3f{
    let toward=pow(max(0.,dot(ray,f.sunlight.xyz)),3.);
    let warm=dusk()*(0.32+0.68*toward);
    let day=mix(vec3f(0.89,0.92,0.94),vec3f(1.15,0.61,0.30),warm);
    return mix(vec3f(0.105,0.15,0.235),day,f.sunlight.w);
}

struct Sky { @builtin(position) clip:vec4f, @location(0) ray:vec3f }
@vertex fn sky_vertex(@builtin(vertex_index) i:u32)->Sky{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u))*2.-1.;
    return Sky(vec4f(p,0.,1.),(f.inverse_vp*vec4f(p,1.,1.)).xyz);
}
@fragment fn sky_pixel(v:Sky)->@location(0) vec4f{
    let ray=normalize(v.ray);
    let daylight=f.sunlight.w;
    let sun=max(0.,dot(ray,f.sunlight.xyz));
    let warm=dusk();
    let top=mix(vec3f(0.014,0.026,0.064),vec3f(0.046,0.237,0.464),daylight);
    let base=horizon(ray);
    let air=1.-exp(-max(ray.y,0.)*3.9);
    var sky=mix(base,top,air);
    let solar=mix(vec3f(1.,0.87,0.71),vec3f(1.,0.57,0.26),warm);
    sky+=solar*daylight*(pow(sun,12.)*0.17+pow(sun,260.)*0.48);
    // Sample the sun-facing edge and the neighbouring cloud interior.
    // Keeping this on sky fragments avoids a volume pass on every pixel.
    let plane=ray.xz/(max(0.,ray.y)+0.067);
    let drift=f.climate.w*vec2f(0.00115,0.00038);
    let st=plane*vec2f(0.049,0.073)+drift+f.eye.xz/32000.;
    let flank=turbulence(st+f.sunlight.xz*0.012).x;
    let billow=turbulence(st).x;
    let detail=turbulence(st*3.46-drift*1.7).x;
    let fluff=billow*0.69+detail*0.24+turbulence(st*10.3-drift*6.2).r*0.07;
    let threshold=0.69-f.climate.y*0.431;
    let cloud=smoothstep(threshold,threshold+0.086,fluff)*smoothstep(0.,0.105,ray.y)*smoothstep(0.,0.19,f.climate.y);
    let edge=smoothstep(-0.05,0.21,billow-flank+0.055);
    let rim=1.-smoothstep(0.025,0.14,fluff-threshold);
    let body=mix(vec3f(0.66,0.736,0.824),vec3f(0.57,0.452,0.47),warm);
    let density=smoothstep(0.,0.32,fluff-threshold);
    let cloudLight=body*(1.-0.266*density)+solar*(0.09+0.22*edge+rim*0.18+pow(sun,7.)*0.19);
    sky=mix(sky,mix(vec3f(0.062,0.083,0.155),cloudLight,daylight),cloud*0.92);
    sky+=solar*(1.-cloud*0.86)*daylight*(smoothstep(0.99992,0.99997,sun)+pow(sun,1250.)*0.7);
    // Sparse stars remain fixed as the camera turns. Cloud cover masks them.
    let cell=ray.xy/(abs(ray.z)+1.)*380.;
    let star=hash3(floor(cell));
    sky+=vec3f(0.80,0.88,1.)*step(0.993,star.z)*(1.-smoothstep(0.05,0.35,length(fract(cell)-star.xy)))*(1.-daylight)*(1.-cloud)*smoothstep(0.,0.3,ray.y);
    return vec4f(sky,1.);
}

fn aerial(colour:vec3f,ray:vec3f,dist:f32,height:f32)->vec3f{
    // Denser air low in the valley. At survey altitude keep the whole map readable.
    let density=exp(-max(0.,height-250.)*0.0017);
    let overhead=1.-smoothstep(2000.,15000.,f.eye.y);
    let depth=dist*(0.000146+0.000259*density)*f.climate.x*overhead;
    let alignment=max(0.,dot(ray,f.sunlight.xyz));
    let forward=pow(alignment,6.)*(0.32+0.5*dusk());
    let air=mix(vec3f(0.377,0.562,0.761),vec3f(0.54,0.523,0.639),dusk());
    let scatter=mix(air*(0.18+0.82*f.sunlight.w),horizon(ray),max(forward,smoothstep(0.,2.85,depth)));
    // Approximate low cloud by intersecting the eye ray with a height band.
    // Avoid a full-screen volume march. The same equation shades the treeline.
    let edge=450.+f.mode.z*120.+38.*sin((f.eye.x+ray.x*dist)*0.005+f.climate.w*0.09);
    let span=max(1.,abs(height-f.eye.y));
    let share=clamp((edge-min(height,f.eye.y))/span,0.,1.);
    let fogDepth=overhead*share*f.mode.z*dist*0.00165*smoothstep(0.,120.,edge-min(height,f.eye.y));
    let mist=mix(horizon(ray),vec3f(0.93,0.89,0.83)*f.sunlight.w,0.3);
    let haze=mix(colour,scatter,1.-exp(-depth));
    return mix(haze,mist,1.-exp(-fogDepth));
}
fn hash3(p:vec2f)->vec3f{
    var v=fract(vec3f(p.xyx)*vec3f(0.1031,0.1030,0.0973));
    v+=dot(v,v.yxz+33.33);
    return fract((v.xxy+v.yzz)*v.zyx);
}

// Camera-independent detail, shared by the grid, forest and scree. Bound the
// relief so low flybys are safe and keep the river surface undisturbed.
@group(0) @binding(6) var cliff: texture_2d<f32>;
@group(0) @binding(7) var granite: texture_2d<f32>;
@group(0) @binding(8) var turf: texture_2d<f32>;
@group(0) @binding(9) var crowns: texture_2d<f32>;
@group(0) @binding(11) var shingle: texture_2d<f32>;
@group(0) @binding(10) var stream: texture_2d<f32>;

fn relief(xz:vec2f, land:vec4f, light:vec4f)->f32 {
    let steep=smoothstep(0.15,0.73,length(light.rg*2.-1.));
    let ledge=textureSampleLevel(noise,repeat_noise,xz/345.,0.).r;
    let rubble=textureSampleLevel(granite,repeat_noise,xz/93.,2.).b;
    return clamp((ledge-0.5)*4.+(rubble-0.5)*2.5,-2.,1.8)
        *(0.07+0.93*steep)*(1.-smoothstep(0.,0.22,land.b));
}

fn solarVisibility(light:vec4f)->f32 {
    let skyline=select(light.a,light.b,f.sunlight.x>0.)*1.570796;
    return smoothstep(-0.038,0.052,asin(clamp(f.sunlight.y,-1.,1.))-skyline);
}

fn cloudShade(p:vec2f)->f32 {
    let wind=f.climate.w*vec2f(0.00069,0.00028);
    let deck=textureSampleLevel(noise,repeat_noise,p/8440.+wind,1.).r;
    return 1.-0.60*smoothstep(0.78,1.12,deck+f.climate.y*0.59);
}
fn sunColour()->vec3f {
    return mix(vec3f(0.96,0.855,0.686),vec3f(1.36,0.635,0.268),dusk());
}
// Roll highlights towards white while retaining texture in illuminated snow.
fn develop(c:vec3f)->vec3f {
    let excess=max(vec3f(0.),c-0.75);
    return max(vec3f(0.),min(c,vec3f(0.75))+0.25*excess/(excess+0.25));
}

// Conservative clip test on the survey point before sampling material
// detail. Padding includes the object's full height plus grid displacement.
fn offscreen(xz:vec2f,y:f32,radius:f32)->bool{
    let delta=vec3f(xz.x,y,xz.y)-f.eye.xyz;
    let clip=f.vp*vec4f(delta,1.);
    let side=vec2f(length(vec3f(f.vp[0].x,f.vp[1].x,f.vp[2].x)),
                   length(vec3f(f.vp[0].y,f.vp[1].y,f.vp[2].y)));
    return any(abs(clip.xy)>vec2f(clip.w)+radius*(1.+side));
}
