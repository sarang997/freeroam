struct Surface {
    @builtin(position) clip:vec4f,
    @location(0) pos:vec3f,
    @location(1) @interpolate(flat) level:f32,
}
@vertex fn terrain_vertex(@builtin(vertex_index) index:u32,@location(0) tile:vec4f)->Surface{
    let stride=u32(f.lod.w)+1u;
    let grid=vec2u(index%stride,index/stride);
    let cell=tile.z/f.lod.w;
    let point=tile.xy+vec2f(grid)*cell;
    let d=abs(point-f.eye.xz);
    let metric=max(max(d.x,d.y),f.eye.w)/(f.lod.z*tile.z);
    let morph=smoothstep(f.lod.x,f.lod.y,metric);
    let xz=min(point-vec2f(grid&vec2u(1u))*cell*morph,f.bounds.xy+f.bounds.zw);
    let sample=textureSampleLevel(earth,linear_clamp,uv(xz),0.);
    let y=sample.x;
    let p=vec3f(xz.x,y,xz.y);
    return Surface(f.vp*vec4f(p-f.eye.xyz,1.),p,tile.w);
}

@fragment fn terrain_pixel(s:Surface)->@location(0) vec4f{
    let p=s.pos;
    let st=uv(p.xz);
    let data=textureSample(earth,linear_clamp,st);
    let warp=(turbulence(p.xz/1450.).rg-0.5)*67.+(turbulence(p.xz/238.).rb-0.5)*22.;
    let biome=textureSample(earth,linear_clamp,uv(p.xz+warp));
    let light=textureSample(slope,linear_clamp,st);
    let h=light.rg*2.-1.;
    let normal=normalize(vec3f(h.x,sqrt(max(0.001,1.-dot(h,h))),h.y));
    let eye=p-f.eye.xyz;
    let dist=length(eye);
    let ray=eye/dist;
    let dir=f.sunlight.xyz;
    let day=f.sunlight.w;
    let sunHeight=asin(clamp(dir.y,-1.,1.));
    let ridge=select(light.a,light.b,dir.x>0.)*1.570796;
    let visibility=smoothstep(-0.045,0.065,sunHeight-ridge);
    let g=turbulence((p.xz+vec2f(p.y*0.38,-p.y*0.61))/1700.);
    let grit=turbulence((p.xz+vec2f(p.y*0.35,p.y*0.51))/188.);
    let tiny=turbulence(p.xz/39.);
    let skyCover=turbulence(p.xz/12500.+f.climate.w*vec2f(0.0008,0.00025)).r;
    let shade=1.-0.55*smoothstep(0.8,1.02,skyCover+f.climate.y*0.55);
    let mottling=(g.r-0.5)*0.44+(grit.r-0.5)*0.23;
    let vegetation=mix(biome.g,data.g,0.30);

    let strata=turbulence((vec2f(p.x*0.7+p.z*0.7,p.y*2.1+p.x*0.37-p.z*0.15)+warp*0.31)/112.);
    let arid=smoothstep(4300.,11300.,p.x)*smoothstep(350.,650.,p.y);
    let rock=1.-smoothstep(0.72,0.946,normal.y+mottling*0.64);
    let green=smoothstep(0.04,0.75,vegetation+mottling*1.35);
    let alpine=smoothstep(565.,860.,p.y+100.*mottling);
    let earthTint=mix(vec3f(0.55,0.405,0.285),vec3f(0.51,0.49,0.37),g.b);
    let meadow=mix(earthTint,vec3f(0.46,0.52,0.235),green);
    let forest=mix(meadow,vec3f(0.095,0.235,0.155),smoothstep(0.53,0.96,vegetation+mottling));
    var albedo=mix(forest,vec3f(0.43,0.39,0.335),alpine*0.72);
    albedo=mix(albedo,vec3f(0.48,0.45,0.40)*(.8+grit.g*.4),smoothstep(.63,1.,biome.a));
    albedo=mix(albedo,vec3f(.57,.424,.311),arid*0.8);
    let stone=mix(vec3f(0.245,0.23,0.22),vec3f(0.51,0.47,0.435),g.b);
    albedo=mix(albedo,stone*(0.67+0.6*strata.r+0.1*strata.b),rock);
    let snowHeight=p.y-f.climate.z-205.*arid+170.*mottling+96.*(normal.y-0.88)-min(data.g,0.)*200.;
    let snow=smoothstep(-25.,48.,snowHeight)*smoothstep(0.53,0.82,normal.y+mottling);
    albedo=mix(albedo,vec3f(0.93,0.96,1.),snow);
    let detail=(grit.yz-0.5)*0.34+(tiny.yz-0.5)*0.18;
    let ridges=(strata.rg-0.5)*rock*0.6;
    let n=normalize(normal+vec3f(detail.x+ridges.x,0.,detail.y+ridges.y)*(0.55+rock)*(1.-snow*0.7));
    let diffuse=max(dot(n,dir),0.)*visibility*shade;
    let fill=vec3f(0.47,0.59,0.76)*(0.73+normal.y*0.27)*(0.26+day*0.74);
    let key=mix(vec3f(0.87,0.77,0.62),vec3f(1.13,0.56,0.26),dusk());
    let grain=1.+(tiny.g-0.5)*0.095+(g.r-0.5)*0.47+(grit.r-0.5)*0.35+(tiny.r-0.5)*0.23;
    var colour=albedo*(fill+key*diffuse)*grain;
    if f.mode.w>0. && dist<655. && data.g>0.54 {
        // Soft contact around the base of each nearby stand. The same hash
        // places the matching crown in the instanced forest pass.
        let cell=floor(p.xz/7.);
        let tree=hash3(cell);
        let r=length(fract(p.xz/7.)-tree.xy);
        let fade=(1.-smoothstep(465.,655.,dist))*(1.-smoothstep(590.,740.,p.y));
        let shadow=(1.-smoothstep(0.,0.49,r))*step(0.54+0.30*tree.z,data.g);
        colour*=1.-0.62*shadow*fade;
    }
    let wet=smoothstep(0.27,0.52,data.b);
    let fresnel=pow(1.-clamp(-ray.y,0.,1.),4.);
    let water=mix(vec3f(0.094,0.38,0.405)*(0.5+0.45*visibility),horizon(ray),0.14+0.63*fresnel)+vec3f((tiny.b-0.5)*0.12);
    colour=mix(colour,water*(0.32+0.68*day),wet);
    if f.mode.x==1. {colour=vec3f(0.29,0.34,0.39)+vec3f(0.71,0.61,0.48)*diffuse;}
    if f.mode.x==2. {
        colour=(vec3f(0.55)+0.37*cos(vec3f(0.,2.,4.)+s.level*1.7))*(0.6+0.4*diffuse);
        return vec4f(colour,1.);
    }
    if f.mode.x==3. {return vec4f(0.31,0.85,0.72,1.);}
    return vec4f(aerial(colour,ray,dist,p.y),1.);
}
