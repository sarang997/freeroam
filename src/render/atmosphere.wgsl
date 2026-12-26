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
    let top=mix(vec3f(0.012,0.025,0.08),vec3f(0.095,0.315,0.58),daylight);
    let base=horizon(ray);
    var sky=mix(base,top,1.-exp(-max(ray.y,0.)*3.1));
    sky+=vec3f(1.,0.7,0.40)*daylight*(pow(sun,12.)*0.14+pow(sun,250.)*0.35+smoothstep(0.99992,0.99997,sun));
    // Two wind-driven layers on a curved sky. Suppress the horizon singularity.
    let plane=ray.xz/(max(0.,ray.y)+0.075);
    let drift=f.climate.w*vec2f(0.0025,0.0007);
    let fluff=turbulence(plane*vec2f(0.055,0.085)+drift).x*0.72+
              turbulence(plane*0.19+drift*2.).x*0.28;
    let cloud=smoothstep(0.68-f.climate.y*0.42,0.85-f.climate.y*0.42,fluff)*smoothstep(0.,0.105,ray.y)*smoothstep(0.,0.24,f.climate.y);
    let edge=mix(vec3f(0.95,0.97,1.),vec3f(1.,0.72,0.48),dusk());
    sky=mix(sky,mix(vec3f(0.1,0.13,0.22),edge*(1.20-0.5*fluff),daylight),cloud*0.9);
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
    let depth=dist*(0.000105+0.000215*density)*f.climate.x*overhead;
    let scatter=mix(vec3f(0.37,0.56,0.77)*(0.18+0.82*f.sunlight.w),horizon(ray),smoothstep(0.,2.85,depth));
    // Approximate low cloud by intersecting the eye ray with a height band.
    // Avoid a full-screen volume march. The same equation shades the treeline.
    let edge=450.+f.mode.z*120.+38.*sin((f.eye.x+ray.x*dist)*0.005+f.climate.w*0.09);
    let span=max(1.,abs(height-f.eye.y));
    let share=clamp((edge-min(height,f.eye.y))/span,0.,1.);
    let fogDepth=overhead*share*f.mode.z*dist*0.0019*smoothstep(0.,120.,edge-min(height,f.eye.y));
    let mist=mix(horizon(ray),vec3f(0.93,0.89,0.83)*f.sunlight.w,0.3);
    let haze=mix(colour,scatter,1.-exp(-depth));
    return mix(haze,mist,1.-exp(-fogDepth));
}
fn hash3(p:vec2f)->vec3f{
    var v=fract(vec3f(p.xyx)*vec3f(0.1031,0.1030,0.0973));
    v+=dot(v,v.yxz+33.33);
    return fract((v.xxy+v.yzz)*v.zyx);
}
