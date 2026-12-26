"""Procedural, tileable detail maps. No downloaded images.
Surface array: tangent normal RG, perceptual roughness B, metal coverage A.
One atlas layer per family, multiplied by each glTF material's numeric PBR values.
"""
from kit import *
import numpy as np
def write(name,a,linear=True):
    h,w,c=a.shape
    img=bpy.data.images.new(name,width=w,height=h,alpha=(c==4),float_buffer=False)
    img.colorspace_settings.name='Non-Color' if linear else 'sRGB'
    img.alpha_mode='CHANNEL_PACKED'
    if c==3:a=np.concatenate([a,np.ones((h,w,1))],axis=2)
    img.pixels.foreach_set(np.ascontiguousarray(a,dtype='float32').ravel())
    img.filepath_raw=output('assets/textures/'+name+'.png');img.file_format='PNG'
    img.save()
    return img
def build():
    reset()
    n=512
    rng=np.random.default_rng(47)
    y,x=np.mgrid[0:n,0:n]/n
    def noise(w,h=None):
        h=h or w
        a=rng.normal(0,1,(h,w))
        X=(x*w).astype(int);Y=(y*h).astype(int)
        u=x*w-X;v=y*h-Y
        u=u*u*(3.-2.*u);v=v*v*(3.-2.*v)
        return ((1-v)*((1-u)*a[Y,X]+u*a[Y,(X+1)%w])+v*((1-u)*a[(Y+1)%h,X]+u*a[(Y+1)%h,(X+1)%w]))
    for i,name in enumerate(['plain','limestone','powder coat','aggregate','cedar','woven','lagoon']):
        fine=noise(512);broad=noise(5)*.52+noise(11)*.23+noise(31)*.16
        fleck=(fine>1.82)*1.
        if i==0:z=al=rough=fine*0;metal=np.ones_like(fine)
        if i==1:
            pit=np.clip(1.35*noise(148)-2.3,0,1)
            al=broad*.19+fine*.061-pit*.36+noise(74,7)*.043;z=al*.52
            rough=fine*.085+broad*.13;metal=fine*0
        if i==2:
            chip=np.clip(noise(60,302)-2.28,0,1)
            al=chip*.25+fine*.041+broad*.09+noise(8,430)*.039;z=al*.34
            rough=.04*noise(9,344)+broad*.14+fine*.088;metal=1-chip*.55
        if i==3:
            grit=noise(200)*.064
            al=grit+broad*.14+fine*.082-.19*fleck
            z=al*.61;rough=broad*.074+fine*.053;metal=fine*0
        if i==4:
            al=.14*np.sin(2*pi*(y*42+noise(3,11)*1.3))+.13*noise(6,120)+broad*.12
            z=al*.69;rough=al*.5;metal=fine*0
        if i==5:
            al=np.cos((x+y)*pi*128)*np.sin((y-x)*pi*128)*.27+fine*.041+broad*.086
            z=al*.47;rough=al*.39;metal=fine*0
        if i==6:
            z=noise(32,74)*.66+noise(5,22)+.14*noise(114)
            al=z*.085;rough=al*.27;metal=1+fine*0
        normal=np.stack([np.roll(z,1,1)-np.roll(z,-1,1),np.roll(z,1,0)-np.roll(z,-1,0),np.ones_like(z)],axis=2)
        normal/=np.linalg.norm(normal,axis=2)[:,:,None]
        detail=write('detail_'+str(i),np.clip(np.dstack([normal[:,:,:2]*.5+.5,.65+rough,metal]),0,1))
        base=write('albedo_'+str(i),np.clip(np.dstack([.75+al*.7]*3),0,1))
        # Material authoring library with full RGB tangent normals.
        norm=write('normal_'+str(i),normal*.5+.5)
        m=bpy.data.materials.new(name);m.use_nodes=True;m.use_fake_user=True
        tree=m.node_tree;link=tree.links.new;shader=tree.nodes.get('Principled BSDF')
        for j,img in enumerate([base,norm,detail]):
            tex=tree.nodes.new('ShaderNodeTexImage');tex.image=img;tex.location=(-810,220-j*328)
            if j==0:link(tex.outputs[0],shader.inputs['Base Color'])
            if j==1:
                nm=tree.nodes.new('ShaderNodeNormalMap');nm.location=(-462,-100)
                link(tex.outputs[0],nm.inputs['Color']);link(nm.outputs[0],shader.inputs['Normal'])
            if j==2:
                split=tree.nodes.new('ShaderNodeSeparateColor');split.location=(-455,-420)
                link(tex.outputs[0],split.inputs[0]);link(split.outputs[2],shader.inputs['Roughness'])
                link(tex.outputs['Alpha'],shader.inputs['Metallic'])
        m.asset_mark()
    bpy.ops.file.pack_all()
    save('materials/caldera')
def drift(x, z, occ):
    """Ground snow coverage. Swept traffic lanes, paired tracks and wind scour."""
    from clouds import fields
    noise=fields(x.shape[0], 1288)
    # Long gusts follow the east-west pass. Fresh snow collects along windbreaks.
    grain=noise(9,42)*.14+noise(34,112)*.06+noise(175,357)*.025
    drift=.42+grain+.18*noise(13,11)+.46*np.tanh(occ*1.7)
    wear=np.zeros_like(x)
    for sign in (-1,1):
        lane=z-sign*(5.46+.51*np.sin(x*.26))
        tracks=np.maximum(np.exp(-((abs(lane)-.78)/.23)**2), np.exp(-(lane/1.92)**4)*.3)
        bend=np.hypot(x+sign*6.8, abs(z)-13.4)-8.3
        wear+=tracks*.56+np.exp(-((abs(bend)-.78)/.22)**2)*.39
    # Keep the platform and the covered tram terminus clear.
    roof=np.maximum(np.abs(x-5.)-8.7,np.abs(z-20.65)-6.1)
    return np.clip((drift-wear)*np.clip(roof+.38,.11,1.),0,1)

def bake(name="caldera"):
    # Analytic diffuse sky visibility over the apron. Each elevated volume
    # subtracts its approximate hemispherical solid angle. Stored in world XZ.
    data=json.loads(Path(output(f'assets/maps/{name}.json')).read_text())
    z,x=np.mgrid[0:1024,0:1024]/1024*72-36
    occ=np.zeros_like(x)
    for s in data['solids']:
        cx,cy,cz=s['center'];sx,sy,sz=s['size']
        if cy<0 or cy>sy*.5+.3:continue
        dx=np.maximum(abs(x-cx)-sx*.5,0);dz=np.maximum(abs(z-cz)-sz*.5,0)
        d=np.sqrt(dx*dx+dz*dz)
        occ+=np.arctan2(sy,d+.012)/pi*(.24*np.exp(-d/2.4)+.54*np.exp(-d/.35)+.51*np.exp(-d/.06))
    occlusion=np.clip(np.exp(-occ),.19,1.)
    from clouds import apron
    # The RGB bake stays linear. Alpha stores lane wear in the same world UVs.
    if name=="fjell":
        write("fjell_light",np.dstack([occlusion**1.08,occlusion,occlusion**.79,drift(x,z,occ)]))
    else:
        write('caldera_light',np.dstack([occlusion*.97,occlusion,occlusion**.8,apron(x,z,occ)]))
