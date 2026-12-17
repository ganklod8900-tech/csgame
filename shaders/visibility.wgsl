// Conservative visibility of static world cells from this frame's opaque prepass.
// Pixel depth is never rescaled. One value bounds a full 16x16 tile.
struct View { vp: mat4x4<f32> };
struct Cell { lo: vec3<f32>, first: u32, hi: vec3<f32>, count: u32 };
struct Indirect { count: u32, instances: u32, first: u32, vertex: i32, instance: u32 };
struct Counters { visible:atomic<u32>, outside:atomic<u32>, hidden:atomic<u32>, bits:array<atomic<u32>> };
@group(0) @binding(0) var<uniform> view:View;
@group(0) @binding(1) var z_buffer:texture_depth_2d;
@group(0) @binding(2) var<storage,read_write> farthest:array<f32>;
@group(0) @binding(3) var<storage,read> cells:array<Cell>;
@group(0) @binding(4) var<storage,read_write> args:array<Indirect>;
@group(0) @binding(5) var<storage,read_write> totals:Counters;
var<workgroup> values:array<f32,64>;
@compute @workgroup_size(8,8)
fn reduce(@builtin(global_invocation_id) id:vec3<u32>,
          @builtin(local_invocation_index) idx:u32,
          @builtin(workgroup_id) group_id:vec3<u32>){
    let dims=textureDimensions(z_buffer);
    let max_pixel=vec2<i32>(dims)-1;
    let p=vec2<i32>(id.xy*2u);
    let z0=textureLoad(z_buffer,min(p,max_pixel),0);
    let z1=textureLoad(z_buffer,min(p+vec2(1,0),max_pixel),0);
    let z2=textureLoad(z_buffer,min(p+vec2(0,1),max_pixel),0);
    let z3=textureLoad(z_buffer,min(p+vec2(1),max_pixel),0);
    values[idx]=max(max(z0,z1),max(z2,z3));
    workgroupBarrier();
    for(var step=32u;step>0u;step>>=1u){
        if idx<step {values[idx]=max(values[idx],values[idx+step]);}
        workgroupBarrier();
    }
    if idx==0u{farthest[group_id.y*((dims.x+15u)/16u)+group_id.x]=values[0];}
}
@compute @workgroup_size(64)
fn compact(@builtin(global_invocation_id) id:vec3<u32>){
    if id.x>=arrayLength(&cells){return;}
    let cell=cells[id.x];
    var plane=63u;
    var crossing=false;
    var lo=vec2(1.0);var hi=vec2(0.0);var near_z=1.;
    for(var k=0u;k<8u;k++){
        let p=select(cell.lo,cell.hi,(vec3(k)&vec3(1u,2u,4u))!=vec3(0u));
        let q=view.vp*vec4(p,1.);
        var mask=select(0u,1u,q.x < -q.w);
        mask|=select(0u,2u,q.x > q.w);
        mask|=select(0u,4u,q.y < -q.w);
        mask|=select(0u,8u,q.y > q.w);
        mask|=select(0u,16u,q.z < 0.);
        mask|=select(0u,32u,q.z > q.w);
        plane&=mask;
        if q.w<=0.00001 || q.z<=0. {crossing=true;continue;}
        let uv=q.xy/q.w*vec2(.5,-.5)+.5;
        lo=min(lo,uv);hi=max(hi,uv);
        near_z=min(near_z,0.07+0.93*q.z/q.w);
    }
    if plane!=0u{atomicAdd(&totals.outside,1u);return;}
    if !crossing {
        let dims=textureDimensions(z_buffer);
        let tiles=(dims+15u)/16u;
        let a=min(vec2<u32>(max(lo*vec2<f32>(dims)-2.,vec2(0.)))/16u,tiles-1u);
        let b=min(vec2<u32>(max(hi*vec2<f32>(dims)+2.,vec2(0.)))/16u,tiles-1u);
        var hidden=true;
        // Very large objects and partially visible tiles pass conservatively.
        if (b.x-a.x+1u)*(b.y-a.y+1u)<=640u{
            for(var y=a.y; y<=b.y && hidden; y++){
                for(var x=a.x;x<=b.x;x++){
                    if farthest[x+y*tiles.x]>=near_z-.000003{hidden=false;break;}
                }
            }
            if hidden{atomicAdd(&totals.hidden,1u);return;}
        }
    }
    atomicAdd(&totals.visible,1u);
    atomicOr(&totals.bits[id.x/32u],1u<<(id.x%32u));
}
// Stable compaction ensures a consistent tie break for coplanar triangles.
// Each invocation owns 32 consecutive cells, independent of workgroup scheduling.
@compute @workgroup_size(64)
fn emit_draws(@builtin(global_invocation_id) id:vec3<u32>){
    if id.x>=arrayLength(&totals.bits){return;}
    var mask=atomicLoad(&totals.bits[id.x]);
    if mask==0u{return;}
    var slot=0u;
    for(var i=0u;i<id.x;i++){
        slot+=countOneBits(atomicLoad(&totals.bits[i]));
    }
    while mask!=0u{
        let cell=cells[id.x*32u+firstTrailingBit(mask)];
        args[slot]=Indirect(cell.count,1u,cell.first,0,0u);
        slot++;
        mask&=mask-1u;
    }
}
