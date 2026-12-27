// Tide • HDR resolve. All passes run at the requested framebuffer resolution.
struct Frame {
    vp: mat4x4<f32>, inv: mat4x4<f32>, near_light: mat4x4<f32>, far_light: mat4x4<f32>,
    eye_time: vec4<f32>, sun: vec4<f32>, options: vec4<f32>, params: vec4<f32>,
    fog: array<vec4<f32>, 8>,
};
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var hdr: texture_2d<f32>;
@group(0) @binding(2) var surface: texture_2d<f32>;
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var linear_sampler: sampler;
@vertex fn vertex(@builtin(vertex_index) id:u32)->@builtin(position) vec4<f32>{
    return vec4(select(-1.0,3.0,id==1u),select(-1.0,3.0,id==2u),0.0,1.0);
}
fn world(uv:vec2<f32>,z:f32)->vec3<f32>{
    let d=select((z-.07)/.93,z/.06,z<.07);
    let p=frame.inv*vec4(uv*vec2(2.,-2.)+vec2(-1.,1.),d,1.);
    return p.xyz/max(.0001,p.w);
}
fn read_z(pos:vec2<f32>)->f32{
    let dims=vec2<i32>(textureDimensions(depth));
    return textureLoad(depth,clamp(vec2<i32>(pos),vec2(0),dims-vec2(1)),0);
}
fn sample_color(uv:vec2<f32>)->vec3<f32>{
    return textureSampleLevel(hdr,linear_sampler,uv,0.).rgb;
}
fn luminance(c:vec3<f32>)->f32{return dot(c,vec3(.299,.587,.114));}
fn fxaa(uv:vec2<f32>,px:vec2<f32>,center:vec3<f32>)->vec3<f32>{
    let nw=luminance(sample_color(uv-px));
    let ne=luminance(sample_color(uv+px*vec2(1.,-1.)));
    let sw=luminance(sample_color(uv+px*vec2(-1.,1.)));
    let se=luminance(sample_color(uv+px));
    let low=min(min(nw,ne),min(sw,se));let high=max(max(nw,ne),max(sw,se));
    if high-low<max(.034,high*.15){return center;}
    let dir=vec2(sw+se-nw-ne,nw+sw-ne-se);
    let step=clamp(dir/(min(abs(dir.x),abs(dir.y))+max(.008,(nw+ne+sw+se)*.03125)),vec2(-7.),vec2(7.))*px;
    let a=.5*(sample_color(uv-step*.1667)+sample_color(uv+step*.1667));
    let b=.5*a+.25*(sample_color(uv-step*.5)+sample_color(uv+step*.5));
    let l=luminance(b);
    return mix(center,select(b,a,l<low||l>high),.67);
}
fn occlude(pos:vec2<f32>,px:vec2<f32>,w:vec3<f32>,n:vec3<f32>)->f32{
    var value=0.;
    let r=clamp(100./max(distance(w,frame.eye_time.xyz),.2),2.,23.);
    for(var j=0;j<8;j++){
        let a=f32(j)*2.39996;
        let p=pos+vec2(cos(a),sin(a))*r*(f32(j)+1.)/8.;
        let z=read_z(p);
        if z<.07||z>=1.{continue;}
        let delta=world((floor(p)+.5)*px,z)-w;
        let d=length(delta);
        value+=max(0.,dot(n,delta)/max(.001,d)-.09)*max(0.,1.-d*1.56);
    }
    return clamp(1.-value*.248,.54,1.);
}
fn ssr(w:vec3<f32>,ray:vec3<f32>,px:vec2<f32>,rough:f32)->vec4<f32>{
    var walk=w;
    for(var j=0;j<16;j++){
        walk+=ray*(.11+f32(j)*.065);
        let p=frame.vp*vec4(walk,1.);
        let uv=p.xy/p.w*vec2(.5,-.5)+.5;
        if any(uv<=vec2(.01))||any(uv>=vec2(.99))||p.w<=0.{break;}
        let z=read_z(uv/px);
        if z<.07||z>=1.{continue;}
        let delta=length(walk-frame.eye_time.xyz)-length(world(uv,z)-frame.eye_time.xyz);
        let thickness=.17+f32(j)*.02;
        if delta>0.&&delta<thickness{
            // Fade uncertain intersections and reject rays emerging from a wall.
            let normal=textureLoad(surface,vec2<i32>(uv/px),0).rgb*2.-1.;
            let facing=smoothstep(.02,.44,-dot(normal,ray));
            let edge=min(uv,vec2(1.)-uv);
            let confidence=facing*smoothstep(.01,.075,min(edge.x,edge.y))
                *smoothstep(0.,.03,delta)*(1.-smoothstep(.45,1.,delta/thickness));
            if confidence<=0.{break;}
            // Roughness widens the reflected footprint as the ray travels.
            let r=px*(.5+rough*rough*(4.+f32(j)));
            let s=r*vec2(-1.,1.);
            let reflected=(sample_color(uv-r)+sample_color(uv+r)+sample_color(uv-s)+sample_color(uv+s))*.25;
            return vec4(reflected,confidence*(1.-f32(j)/16.));
        }
    }
    return vec4(0.);
}
fn hash(p:vec3<f32>)->f32{
    let q=fract(p*.1031);
    let u=q+dot(q,q.yzx+33.33);
    return fract((u.x+u.y)*u.z);
}
fn noise(p:vec3<f32>)->f32{
    let g=floor(p);let x=fract(p);let f=x*x*(3.-2.*x);
    let a=vec3(1.,0.,0.);let b=a.yxz;let c=a.yzx;
    return mix(mix(mix(hash(g),hash(g+a),f.x),mix(hash(g+b),hash(g+a+b),f.x),f.y),
        mix(mix(hash(g+c),hash(g+c+a),f.x),mix(hash(g+b+c),hash(g+a+b+c),f.x),f.y),f.z);
}
fn smoke(base:vec3<f32>,dir:vec3<f32>,distance:f32)->vec3<f32>{
    var c=base;
    for(var j=0u;j<u32(frame.params.z);j++){
        let sphere=frame.fog[j];
        let q=frame.eye_time.xyz-sphere.xyz;
        let b=dot(q,dir);
        let d=b*b-dot(q,q)+sphere.w*sphere.w;
        if d<=0.{continue;}
        let start=max(0.,-b-sqrt(d));let end=min(distance,-b+sqrt(d));
        if end<start{continue;}
        let step=(end-start)/10.;
        var opacity=0.;var light=0.;
        for(var k=0;k<10;k++){
            let at=q+dir*(start+step*(f32(k)+.5));
            let turbulence=noise(at*1.41-vec3(.06,.12,0.)*frame.eye_time.w);
            let density=smoothstep(.0,.7,(sphere.w-length(at))*1.28+turbulence-.46);
            opacity+=density*step;
            light+=density*(.21*at.y+.28*turbulence+.34)*step;
        }
        c=mix(c,vec3(.65,.74,.8)*max(.26,light/max(.001,opacity)),1.-exp(-2.3*opacity));
    }
    return c;
}
fn film(x:vec3<f32>)->vec3<f32>{
    return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),vec3(0.),vec3(1.));
}
@fragment fn fragment(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let px=1./vec2<f32>(textureDimensions(hdr));
    let uv=p.xy*px;
    let z=read_z(p.xy);
    let w=world(uv,z);
    let dir=normalize(w-frame.eye_time.xyz);
    let flags=u32(frame.options.y);
    var c=sample_color(uv);
    if (flags&1u)!=0u{c=fxaa(uv,px,c);}
    if z<.999999{
        let aux=textureLoad(surface,vec2<i32>(p.xy),0);
        let n=normalize(aux.rgb*2.-1.);
        if z>.07{
            if (flags&2u)!=0u{c*=occlude(p.xy,px,w,n);}
            if (flags&4u)!=0u&&aux.a<.46{
                let reflection=ssr(w+n*.04,reflect(dir,n),px,aux.a);
                let fresnel=.07+.36*pow(1.-clamp(dot(-dir,n),0.,1.),4.);
                let gloss=1.-smoothstep(.17,.46,aux.a);
                c=mix(c,reflection.rgb,reflection.a*gloss*fresnel);
            }
        }
    }
    if (flags&8u)!=0u{
        var glow=vec3(0.);
        for(var k=0;k<12;k++){
            let t=f32(k)*2.39996;
            let coord=uv+vec2(cos(t),sin(t))*px*(2.+f32(k)*.92);
            glow+=clamp(sample_color(coord)-vec3(1.32),vec3(0.),vec3(4.));
        }
        c+=glow*.017;
    }
    if z>.07&&frame.params.z>0.{c=smoke(c,dir,length(w-frame.eye_time.xyz));}
    let offset=uv-.5;
    c*=1.-.23*dot(offset,offset);
    c=film(c*frame.options.z);
    if frame.options.w<.5{c=pow(c,vec3(.45455));}
    return vec4(c,1.);
}
