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
    let y=sample.x+relief(xz,sample,textureSampleLevel(slope,linear_clamp,uv(xz),0.));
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
    let canopy=mix(1.,shadeAt(p),solarVisibility(light));
    let sun=solarVisibility(light)*cloudShade(p.xz)*canopy;
    let g=turbulence((p.xz+vec2f(p.y*0.38,-p.y*0.61))/1700.);
    let grit=turbulence((p.xz+vec2f(p.y*0.35,p.y*0.51))/188.);
    let tiny=turbulence(p.xz/39.);
    // Blend scanned detail in different projections. Side projections
    // preserve strata on cliff faces while meadow detail stays horizontal.
    let xy=vec2f(p.x-0.21*p.z,-p.y+0.19*p.x-0.09*p.z);
    let zy=vec2f(p.z+0.38*p.x,-p.y-0.15*p.z+0.09*p.x);
    let steepX=textureSample(cliff,repeat_noise,zy/vec2f(79.,61.));
    let steepZ=textureSample(cliff,repeat_noise,xy/vec2f(64.,46.));
    let slabs=mix(steepZ,steepX,smoothstep(-0.27,0.27,abs(h.x)-abs(h.y)));
    let face=p.xz+vec2f(0.14,-0.17)*p.y;
    let crags=textureSample(granite,repeat_noise,(face+warp*0.13)/179.);
    let chips=textureSample(granite,repeat_noise,vec2f(face.y,-face.x)/27.);
    let grass=textureSample(turf,repeat_noise,p.xz/79.);
    let field=textureSample(turf,repeat_noise,(face+warp*0.36)/426.);
    let mottling=(g.r-0.5)*0.47+(grit.r-0.5)*0.22+(field.b-0.5)*0.30;
    let vegetation=mix(biome.g,data.g,0.38);
    let arid=smoothstep(4300.,11300.,p.x)*smoothstep(350.,650.,p.y);
    let tilt=length(h);
    let rock=smoothstep(0.24,0.61,tilt-mottling*0.4+0.24*(0.5-crags.b)+arid*0.18);
    let green=smoothstep(0.01,0.66,vegetation+mottling*1.56);
    let alpine=smoothstep(565.,860.,p.y+100.*mottling);
    let earthTint=mix(vec3f(0.52,0.389,0.255),vec3f(0.52,0.47,0.34),g.r);
    let meadow=mix(earthTint,vec3f(0.43,0.479,0.208),green);
    let woody=smoothstep(0.38,0.91,vegetation+mottling)*(1.-alpine);
    let forest=mix(meadow,vec3f(0.097,0.193,0.119),woody);
    var albedo=mix(forest,vec3f(0.52,0.429,0.32),alpine*0.77);
    albedo=mix(albedo,vec3f(0.405,0.367,0.25),smoothstep(0.42,1.,biome.a)*0.64);
    albedo=mix(albedo,vec3f(0.63,0.47,0.34),arid*0.87);
    let stone=mix(vec3f(0.305,0.292,0.284),vec3f(0.529,0.486,0.432),g.r);
    let fractured=mix(crags,slabs,0.17+0.47*tilt);
    let material=mix(mix(grass,field,0.28),fractured,rock);
    albedo=mix(albedo,stone+arid*vec3f(0.124,0.061,0.025),rock);
    let exposed=(crags.b-0.5)*0.27+(chips.b-0.5)*0.13+mottling*0.45;
    let snowHeight=p.y-f.climate.z-162.*arid+137.*mottling+90.*(normal.y-0.88)-min(data.g,0.)*134.;
    let snow=smoothstep(-20.,32.,snowHeight+exposed*99.)*(1.-smoothstep(0.46,0.77,tilt-exposed));
    albedo=mix(albedo,vec3f(0.86,0.912,0.98),snow);
    let micro=(material.rg-0.5)*1.53+(chips.rg-0.5)*0.69+(tiny.gb-0.5)*0.19;
    let bump=micro*(0.46+rock*1.55)*(1.-snow*0.66);
    let n=normalize(normal+vec3f(bump.x,0.,bump.y));
    let diffuse=max(0.,dot(n,dir))*sun;
    let ao=(0.46+0.54*material.a)*(1.-min(0.42,0.52*(light.b+light.a)));
    let fill=vec3f(0.478,0.572,0.686)*(0.74+normal.y*0.26)*(0.22+day*0.78)*ao*(0.81+0.19*canopy);
    let grain=1.+(material.b-0.5)*0.99+(chips.b-0.5)*0.39+(g.r-0.5)*0.38+(grit.r-0.5)*0.24;
    let textureLight=mix(grain,0.99+0.11*(grain-0.99),snow);
    var colour=albedo*(fill+sunColour()*diffuse)*textureLight;
    if f.mode.w>0. && dist<1380. && data.g>0.32 {
        let cell=floor(p.xz/pineSpacing());
        let tree=hash3(cell);
        let offset=fract(p.xz/pineSpacing())-(0.09+0.82*tree.xy);
        let fade=1.-smoothstep(638.+tree.x*282.,1080.+tree.x*282.,dist);
        let shade=length((offset+vec2f(dir.x*0.27,0.))*vec2f(0.65,1.));
        let grouping=textureSampleLevel(noise,repeat_noise,p.xz/420.,1.).r;
        let shadow=(1.-smoothstep(0.04,0.48,shade))*step(tree.z,min(coverage(data,p.y),smoothstep(0.16,0.535,grouping+0.09)));
        colour*=1.-(0.47)*shadow*fade;
    }
    var wake=0.;
    let dx=dpdx(p.xz);
    let dz=dpdy(p.xz);
    if dist<270. {
        let gravel=textureSampleGrad(shingle,repeat_noise,p.xz/5.4,dx/5.4,dz/5.4);
        let grassBlade=textureSampleGrad(turf,repeat_noise,p.xz/6.5,dx/6.5,dz/6.5);
        let margin=smoothstep(0.01,0.18,data.b+0.13*(tiny.r-0.4));
        let pebbles=mix(grassBlade,gravel,margin);
        let bank=mix(albedo,vec3f(0.375,0.35,0.324),margin);
        let stones=normalize(n+vec3f(pebbles.r-0.5,0.,pebbles.g-0.5)*(0.56+1.43*margin));
        let lightBank=fill+sunColour()*max(0.,dot(stones,dir))*sun;
        let local=bank*lightBank*(0.29+pebbles.b*1.39)*(0.39+0.61*pebbles.a);
        colour=mix(colour,local,(1.-smoothstep(85.,265.,dist))*max(0.56*(1.-snow),margin));
        let cell=floor(p.xz/BOULDER_SPACING);
        let luck=hash3(cell+220.2);
        let shape=hash3(cell-302.9);
        let centre=(cell+0.13+0.74*luck.xz)*BOULDER_SPACING;
        let group=textureSampleLevel(noise,repeat_noise,centre/225.,1.).r;
        let soil=textureSampleLevel(earth,linear_clamp,uv(centre),0.);
        let incline=textureSampleLevel(slope,linear_clamp,uv(centre),0.);
        let chance=boulderChance(soil,length(incline.rg*2.-1.),group);
        let size=(0.59+shape.z*shape.z*2.65)*(1.-smoothstep(150.,270.,dist));
        let offset=p.xz-centre+vec2f(dir.x*size*0.43,0.);
        let r=length(p.xz-centre)/max(size,0.01);
        let edge=abs(fract(p.xz/BOULDER_SPACING)-0.5);
        wake=(1.-smoothstep(0.36,0.50,max(edge.x,edge.y)))*step(luck.y,chance)*(1.-smoothstep(0.74,1.49,r))*smoothstep(0.,0.4,size);
        colour*=1.-step(luck.y,chance)*0.57*(1.-smoothstep(0.,1.48*size+0.01,length(offset)));
    }
    let wet=smoothstep(0.255,0.40,data.b+0.18*(grit.r-0.5)+0.08*(tiny.g-0.5));
    if wet>0. {
        colour=mix(colour,waterColour(p,ray,dist,data.b,sun,wake),wet);
    }
    colour=develop(colour);
    if f.mode.x==1. {colour=vec3f(0.29,0.34,0.39)+vec3f(0.71,0.61,0.48)*diffuse;}
    if f.mode.x==2. {
        colour=(vec3f(0.55)+0.37*cos(vec3f(0.,2.,4.)+s.level*1.7))*(0.6+0.4*diffuse);
        return vec4f(colour,1.);
    }
    if f.mode.x==3. {return vec4f(0.31,0.85,0.72,1.);}
    return vec4f(aerial(colour,ray,dist,p.y),1.);
}
