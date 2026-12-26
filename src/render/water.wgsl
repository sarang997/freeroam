// Sample the elevation field along a reflected view ray. Only water fragments
// pay for this approximation. A crossing shades the opposite slope,
// otherwise the ray sees sky. No history buffer or second scene render.
fn reflection(p:vec3f,dir:vec3f)->vec3f {
    let sun=max(0.,dot(dir,f.sunlight.xyz));
    let sky=mix(horizon(dir),vec3f(0.21,0.46,0.72)*f.sunlight.w,smoothstep(0.,0.65,dir.y));
    var t=13.;
    // Integrate partial coverage around the reflected skyline. The broad
    // lobe prevents a binary sky/land flicker across subpixel ripples.
    var weight=0.;
    var colour=vec3f(0.);
    for(var i=0;i<11;i+=1){
        let q=p+dir*t;
        let bank=textureSampleLevel(earth,linear_clamp,uv(q.xz),0.);
        let width=2.+0.105*t;
        let hit=smoothstep(-width,width,bank.x-q.y-1.3)*(1.-smoothstep(0.07,0.37,bank.b));
        let ground=mix(vec3f(0.32,0.31,0.27),vec3f(0.069,0.177,0.151),max(0.,bank.g));
        let snow=smoothstep(-15.,90.,bank.x-f.climate.z);
        let tint=mix(ground,vec3f(0.81,0.86,0.94),snow);
        let amount=(1.-weight)*hit;
        colour+=mix(tint*(0.22+0.78*f.sunlight.w),sky,0.11+0.51*smoothstep(0.,2600.,t))*amount;
        weight+=amount;
        t*=1.63;
    }
    return colour+(1.-weight)*(sky+vec3f(0.44,0.33,0.18)*pow(sun,24.)*f.sunlight.w);
}

// Two overlapping flow phases keep distortion bounded on bends.
fn waterColour(p:vec3f,ray:vec3f,d:f32,mask:f32,sun:f32,wake:f32)->vec3f {
    let flow=(textureSampleLevel(stream,linear_clamp,uv(p.xz),0.).rg*255.-128.)/127.;
    let speed=length(flow);
    let time=f.climate.w;
    let a=fract(time*0.26);
    let b=fract(time*0.26+0.5);
    let lod=clamp(log2(max(1.,d*0.016)),0.,6.);
    let v=flow*0.22+vec2f(0.011,0.024);
    let w1=textureSampleLevel(noise,repeat_noise,p.xz/41.-v*a,lod);
    let w2=textureSampleLevel(noise,repeat_noise,p.xz/41.-v*b+0.37,lod);
    let wave=mix(w2,w1,1.-abs(a*2.-1.));
    let chop=textureSampleLevel(noise,repeat_noise,p.xz/118.+time*vec2f(0.001,-0.002),max(0.,lod-1.));
    let capillary=textureSampleLevel(noise,repeat_noise,p.xz*vec2f(0.095,0.21)+vec2f(-0.075,0.022)*time,lod+1.);
    let fine=textureSampleLevel(noise,repeat_noise,p.xz*vec2f(0.49,0.37)+vec2f(0.066,-0.039)*time,lod+2.);
    let ripple=(fine.bg-0.5)*0.147+(capillary.gb-0.5)*0.22+((wave.gb-0.5)*0.089+(chop.gb-0.5)*0.043)*(0.53+speed);
    let n=normalize(vec3f(ripple.x,1.,ripple.y));
    let r=reflect(ray,n);
    let reflected=reflection(p,normalize(vec3f(r.x,max(0.01,r.y),r.z)));
    let shallow=1.-smoothstep(0.36,0.94,mask+wave.r*0.18);
    let depth=mix(vec3f(0.045,0.229,0.232),vec3f(0.17,0.403,0.364),shallow+0.2*chop.r);
    let day=f.sunlight.w;
    let scatter=depth*(0.58+0.65*sun)*(0.20+0.8*day);
    let fresnel=0.10+0.63*pow(1.-clamp(-dot(n,ray),0.,1.),3.);
    let spec=max(0.,dot(r,f.sunlight.xyz));
    let glint=(pow(spec,360.)*2.3+pow(spec,37.)*0.24)*sun;
    let broken=0.35*wave.r+0.18*chop.r+0.28*capillary.r+0.22*fine.r;
    let foam=smoothstep(0.72,0.94,broken+0.105*shallow+0.07*speed+0.245*wake);
    let silver=pow(max(0.,dot(n,normalize(f.sunlight.xyz-ray))),110.)*sun;
    let water=mix(scatter,reflected,fresnel)+glint*sunColour()+silver*0.57+vec3f(0.13*(broken-0.5));
    return mix(water,vec3f(0.82,0.91,0.94)*(0.45+sun*0.55)*day,foam*0.68);
}
