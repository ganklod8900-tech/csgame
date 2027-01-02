// Tide • clustered forward pass. Linear HDR throughout. Camera looks down -Z.
struct Frame {
    vp: mat4x4<f32>,
    inv: mat4x4<f32>,
    near_light: mat4x4<f32>,
    far_light: mat4x4<f32>,
    eye_time: vec4<f32>,
    sun: vec4<f32>,
    options: vec4<f32>,
    params: vec4<f32>,
    fog: array<vec4<f32>, 8>,
};
struct Object {
    info: vec4<u32>,
    tint: vec4<f32>,
};
struct Light { position_radius: vec4<f32>, color: vec4<f32> };
struct Clusters { lights: array<Light,32>, masks: array<u32,1024> };
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage,read> transforms: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage,read> objects: array<Object>;
@group(0) @binding(3) var<storage,read> grid: Clusters;
@group(1) @binding(0) var albedo: texture_2d_array<f32>;
@group(1) @binding(1) var detail: texture_2d_array<f32>;
@group(1) @binding(2) var lightmap: texture_2d_array<f32>;
@group(1) @binding(3) var probe: texture_cube<f32>;
@group(1) @binding(4) var sun_z: texture_depth_2d_array;
@group(1) @binding(5) var tri: sampler;
@group(1) @binding(6) var pcf: sampler_comparison;
@group(1) @binding(7) var weather: texture_2d<f32>;
struct Attributes {
    base: vec4<f32>,
    pbr: vec4<f32>,
    joints: vec4<u32>,
    weights: vec4<f32>,
};
@group(2) @binding(0) var<storage, read> attributes: array<Attributes>;
struct Input {
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) slot: u32,
    @builtin(instance_index) instance: u32,
};
struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) w: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) base: vec4<f32>,
    @location(4) @interpolate(flat) pbr: vec4<f32>,
    @location(5) @interpolate(flat) flags: vec2<u32>,
};
// Read instance_index at the entry point. Some DX12 translations apply
// the first-instance offset there, but pass an unadjusted SV_InstanceID
// if the entire input struct is forwarded to a helper.
fn skin(slot: u32, palette_base: u32) -> mat4x4<f32>{
    let entry = attributes[slot];
    let joints = entry.joints + vec4<u32>(palette_base);
    let a = transforms[joints.x];
    if entry.weights.x > 0.9999 {return a;}
    return a*entry.weights.x + transforms[joints.y]*entry.weights.y +
        transforms[joints.z]*entry.weights.z + transforms[joints.w]*entry.weights.w;
}
@vertex fn shadow_near(v: Input) -> @builtin(position) vec4<f32>{
    return frame.near_light * (skin(v.slot, objects[v.instance].info.x)*vec4(v.p,1.0));
}
@vertex fn shadow_far(v: Input) -> @builtin(position) vec4<f32>{
    return frame.far_light * (skin(v.slot, objects[v.instance].info.x)*vec4(v.p,1.0));
}
// An affine remap in homogeneous space preserves depth across clipped triangles.
fn camera_clip(clip:vec4<f32>,first:bool)->vec4<f32>{
    let z=select(clip.w*0.07+clip.z*0.93,clip.z*0.06,first);
    return vec4(clip.xy,z,clip.w);
}
@vertex fn prepass(v:Input)->@builtin(position) vec4<f32>{
    return camera_clip(frame.vp*(skin(v.slot, objects[v.instance].info.x)*vec4(v.p,1.)),false);
}
@vertex fn vertex(v: Input) -> Varying {
    let o = objects[v.instance];
    let m = skin(v.slot, o.info.x);
    var out: Varying;
    let w = m*vec4(v.p,1.0);
    out.w = w.xyz;
    out.n = normalize((m*vec4(v.n,0.0)).xyz);
    out.uv = v.uv;
    out.pbr = attributes[v.slot].pbr;
    out.base = attributes[v.slot].base*o.tint;
    out.flags = o.info.yz;
    out.clip = camera_clip(frame.vp*w,o.info.y==1u);
    return out;
}
struct Targets { @location(0) hdr: vec4<f32>, @location(1) aux: vec4<f32> };
fn shadow_sample(pos:vec3<f32>, layer:i32)->f32{
    let uv=pos.xy*vec2(0.5,-0.5)+vec2(0.5);
    if any(uv<=vec2(0.0)) || any(uv>=vec2(1.0)) || pos.z>=1.0 || pos.z<=0.0 { return 1.0; }
    let z=pos.z - select(0.00034,0.00013,layer==0);
    if frame.options.x<2.0 {return textureSampleCompareLevel(sun_z,pcf,uv,layer,z);}
    let step=select(1.0,1.55,frame.options.x>3.0)/f32(textureDimensions(sun_z).x);
    var sum=0.0;
    for(var i=-1;i<=1;i++){for(var j=-1;j<=1;j++){
        sum+=textureSampleCompareLevel(sun_z,pcf,uv+vec2<f32>(f32(i),f32(j))*step,layer,z);
    }}
    return sum/9.0;
}
fn shadow(p: vec3<f32>,n:vec3<f32>)->f32{
    let a=frame.near_light*vec4(p+n*0.015,1.0);
    let edge=max(abs(a.x),abs(a.y));
    if edge<0.91 {return shadow_sample(a.xyz,0);}
    let b=frame.far_light*vec4(p+n*0.039,1.0);
    let far=shadow_sample(b.xyz,1);
    if edge>0.99 {return far;}
    return mix(shadow_sample(a.xyz,0),far,smoothstep(0.91,0.99,edge));
}
fn fresnel(f0:vec3<f32>,angle:f32)->vec3<f32>{
    return f0+(vec3(1.0)-f0)*pow(1.0-clamp(angle,0.0,1.0),5.0);
}
fn brdf(base:vec3<f32>, n:vec3<f32>, v:vec3<f32>, l:vec3<f32>, metal:f32, rough:f32)->vec3<f32>{
    let h=normalize(l+v);
    let nl=max(dot(n,l),0.0);
    let nv=max(dot(n,v),0.0001);
    let nh=max(dot(n,h),0.0);
    let a=rough*rough;
    let d=nh*nh*(a*a-1.0)+1.0;
    let ggx=a*a/max(3.141593*d*d,0.00001);
    let k=(rough+1.0)*(rough+1.0)*0.125;
    let g=0.25/max((nl*(1.0-k)+k)*(nv*(1.0-k)+k),0.0001);
    let F=fresnel(mix(vec3(0.04),base,metal),dot(v,h));
    return ((1.0-metal)*base*(vec3(1.0)-F)*0.31831+F*(ggx*g))*nl;
}
@fragment fn fragment(i:Varying,@builtin(front_facing) front:bool) -> Targets{
    let layer=i32(i.pbr.z);
    var n=normalize(i.n)*select(-1.0,1.0,front);
    let v=normalize(frame.eye_time.xyz-i.w);
    var uv=i.uv;
    if layer==6 {uv=uv*0.24+frame.eye_time.w*vec2(.017,.005);}
    let diff=textureSample(albedo,tri,uv,layer).rgb;
    let bump=textureSample(detail,tri,uv,layer);
    var base=i.base.rgb*diff*1.333333;
    var rough=clamp(i.pbr.x*bump.b*1.54,0.13,1.0);
    let metal=i.pbr.y*bump.a;
    let px=dpdx(i.w);
    let py=dpdy(i.w);
    let tx=dpdx(i.uv);
    let ty=dpdy(i.uv);
    let T=cross(py,n)*tx.x+cross(n,px)*ty.x;
    let B=cross(py,n)*tx.y+cross(n,px)*ty.y;
    let inv=inverseSqrt(max(1e-12,max(dot(T,T),dot(B,B))));
    let xy=(bump.rg*2.0-1.0)*select(0.75,0.0,frame.options.x<0.5);
    n=normalize(n+(T*xy.x+B*xy.y)*inv);
    // A clamped border has zero derivatives. Avoid singular anisotropic footprints
    // across the distant backdrop and sample the bake only on the playable apron.
    let first=i.flags.x==1u;
    var baked=vec3(1.);
    if !first&&frame.sun.w>=0.&&max(abs(i.w.x),abs(i.w.z))<35.9 {
        let lm=textureSampleLevel(lightmap,tri,i.w.xz*vec2(1.,-1.)/72.+vec2(.5),i32(frame.sun.w),0.);
        baked=lm.rgb;
        // Derivative-filtered expansion joints, in metres. No coincident
        // geometry at grazing angles. Coverage decays below a pixel.
        if layer==3 && abs(i.w.y)<.004 && n.y>.65 {
            let size=vec2(2.16,2.34);
            let dist=abs(fract(i.w.xz/size+.5)-.5)*size;
            let footprint=clamp(.5*(abs(px.xz)+abs(py.xz)),vec2(.001),vec2(1.));
            let width=.009;
            let lines=(min(dist+footprint,vec2(width))-max(dist-footprint,vec2(-width)))/(footprint*2.);
            let joint=saturate(max(lines.x,lines.y));
            let tile=floor(i.w.xz/size);
            let tone=fract(52.982*fract(dot(tile,vec2(.06711,.00583))));
            if frame.sun.w<.5 {
                let wear=.67+.40*lm.a;
                base*=mix(vec3(.75,.70,.61),vec3(1.),smoothstep(.19,.65,lm.a));
                base*=(.94+tone*.085)*wear*(1.-.54*joint);
                rough=clamp(rough-.24*(.67-lm.a)+.15*joint,.26,1.);
            } else {
                // Packed snow softens slab joints. Wheel tracks expose damp stone.
                let snow=smoothstep(.28,.69,lm.a+.09*(bump.r-.5));
                let wet=base*vec3(.64,.69,.74)*(.94+tone*.11)*(1.-.53*joint);
                base=mix(wet,vec3(.72,.81,.88)*(.85+.16*lm.a),snow);
                rough=mix(.43,.96,snow);
            }
        }
        if layer==1 || layer==2 {
            let coarse=textureSampleLevel(weather,tri,vec2(i.w.x+i.w.z,i.w.y)*vec2(.053,.042),1.).a;
            let grime=(1.-smoothstep(0.,.95,i.w.y))*(1.-coarse)*.48;
            base*=1.-grime+.19*(coarse-.52);
        }
    }
    let ndv=max(dot(v,n),0.0);
    let sky=textureSampleLevel(probe,tri,n,5.0).rgb;
    let R=reflect(-v,n);
    let env=textureSampleLevel(probe,tri,R,rough*6.0).rgb;
    let f0=mix(vec3(.04),base,metal);
    let reflectivity=fresnel(f0,ndv)*(1.0-0.52*rough);
    let ao=mix(baked,vec3(1.0),smoothstep(0.07,2.34,i.w.y));
    let bounce=vec3(.165,.15,.134)*max(-n.y+.26,0.0);
    let skylight=mix(vec3(.56,.57,.54),vec3(1.17,1.21,1.28),saturate(.63+.55*n.y));
    var color=(sky*skylight+bounce)*base*(1.0-metal)+env*reflectivity*1.13;
    color*=ao;
    let sun=frame.sun.xyz;
    var visibility=shadow(i.w,n);
    if first{visibility=0.36+0.64*visibility;}
    color+=brdf(base,n,v,sun,metal,rough)*visibility*vec3(3.48,3.23,2.83);
    // 16×16×4 world-space cells, one bit per intersecting local light.
    let cell=vec3<u32>(clamp(floor((i.w+vec3(40.0,0.0,40.0))/5.0),vec3(0.0),vec3(15.0,3.0,15.0)));
    var mask=grid.masks[cell.x+cell.z*16u+cell.y*256u];
    while mask!=0u{
        let id=firstTrailingBit(mask);
        let light=grid.lights[id];
        let to=light.position_radius.xyz-i.w;
        let dst=length(to);
        let fall=max(1.0-dst/light.position_radius.w,0.0);
        color+=brdf(base,n,v,to/max(dst,.001),metal,rough)*light.color.xyz*fall*fall*3.5;
        mask=mask&(mask-1u);
    }
    color+=i.pbr.w*base*4.0;
    if first {color+=base*0.13+vec3(0.03,0.046,0.058)*pow(1.0-ndv,3.0);}
    let distance=length(frame.eye_time.xyz-i.w);
    let haze=1.-exp(-max(distance-11.,0.)*mix(.0032,.0077,smoothstep(38.,113.,distance)));
    color=mix(color,vec3(.75,.86,1.04),haze*frame.params.w);
    if i.flags.y==1u{color=base;}
    return Targets(vec4(color,i.base.a),vec4(n*.5+vec3(.5),rough));
}

// Full-screen far triangle. Depth equality limits the fill rate to open sky.
// Sample before antialiasing so fine railings and foliage are filtered with it.
@vertex fn horizon(@builtin(vertex_index) id:u32)->@invariant @builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((id<<1u)&2u),f32(id&2u));
    return vec4<f32>(p*2.-1.,1.,1.);
}
@fragment fn atmosphere(@builtin(position) p:vec4<f32>)->Targets{
    let ndc=p.xy/frame.params.xy*vec2(2.,-2.)+vec2(-1.,1.);
    let w=frame.inv*vec4(ndc,.85,1.);
    let d=normalize(w.xyz-frame.eye_time.xyz*w.w);
    let mu=saturate(dot(d,frame.sun.xyz));
    let height=max(d.y,0.);
    let dome=pow(saturate(height*1.16),.51);
    let horizonColor=vec3(.99,1.24,1.53);
    let zenith=vec3(.028,.165,.45);
    var color=mix(horizonColor,zenith,dome);
    let flow=vec2(-.00094,.00032)*frame.eye_time.w;
    // Project two moving strata at different effective altitudes.
    let uv=d.xz*.149/(height+.146)+vec2(.53,.44);
    let lower=textureSample(weather,tri,uv+flow);
    let upper=textureSample(weather,tri,vec2(.32,.6)+uv*.69-flow*.58);
    let haze=smoothstep(.014,.17,height);
    let wisps=smoothstep(.48,.88,upper.b)*.32*haze;
    let coverage=smoothstep(.475,.667,lower.r+upper.a*.062)*haze;
    let light=smoothstep(.12,.82,lower.g);
    let lining=(1.-coverage)*pow(mu,6.);
    let through=pow(mu,48.);
    let cloud=mix(vec3(.48,.633,.825),vec3(1.64,1.73,1.79),light);
    let silver=vec3(1.,.84,.67)*(.43*lining+.64*through);
    color=mix(color,vec3(1.25,1.39,1.62),wisps);
    color=mix(color,cloud+silver,coverage);
    let glow=.25*pow(mu,9.)+.7*pow(mu,245.)+8.*pow(mu,4100.);
    color+=vec3(1.,.825,.622)*glow*(1.-.84*coverage);
    return Targets(vec4(color,1.),vec4(.5,1.,.5,1.));
}
