"""Geometry and material library. Z up, +Y north. glTF converts to Y up, -Z north."""
import bpy, bmesh, math, random, json, os
from mathutils import Vector,Matrix,Euler,Quaternion
from math import pi,cos,sin,radians as deg
from pathlib import Path
root=Path(__file__).resolve().parents[2]
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.preferences.filepaths.save_version=0
    bpy.context.preferences.edit.use_global_undo=False
    bpy.context.scene.render.fps=30
    random.seed(11)
    palette.clear()

def output(path):
    p=root/path
    p.parent.mkdir(parents=True,exist_ok=True)
    return str(p)
def save(path):
    bpy.ops.wm.save_as_mainfile(filepath=output('blender/'+path+'.blend'),compress=True)
def export(path,anim=False,selection=False):
    p=Path(output('assets/'+path+'.glb'))
    tmp=p.with_suffix('.new.glb')
    result=bpy.ops.export_scene.gltf(filepath=str(tmp),export_format='GLB',export_yup=True,export_texcoords=True,export_normals=True,export_animations=anim,export_extras=True,export_animation_mode='NLA_TRACKS',export_force_sampling=True,export_frame_range=False,export_skins=True,export_apply=False,export_vertex_color='ACTIVE',use_selection=selection,use_renderable=True)
    assert 'FINISHED' in result
    os.replace(tmp,p)
    print('BUILT',p,p.stat().st_size,flush=True)
palette={}
def mat(name,color,rough=.68,metal=.0,layer=0,glow=0,alpha=1):
    if name in palette:return name
    m=bpy.data.materials.new(name+'#'+str(layer))
    m.use_nodes=True
    rgb=[(i/255.)**2.2 for i in bytes.fromhex(color)]
    m.diffuse_color=(*rgb,alpha)
    m.roughness=rough;m.metallic=metal
    bs=m.node_tree.nodes.get('Principled BSDF')
    for key,value in [('Base Color',m.diffuse_color),('Metallic',metal),('Roughness',rough),('Alpha',alpha)]:
        bs.inputs[key].default_value=value
    if alpha<1:m.surface_render_method='BLENDED'
    if glow:
        bs.inputs['Emission Color'].default_value=(*rgb,1)
        bs.inputs['Emission Strength'].default_value=glow
    palette[name]=m
    return name
def obj(name,data=None,parent=None):
    o=bpy.data.objects.new(name,data)
    bpy.context.collection.objects.link(o)
    if parent:o.parent=parent
    return o
def empty(name,pos=(0,0,0),parent=None):
    o=obj(name,None,parent)
    o.location=pos
    o.empty_display_size=.06
    return o

class Mesh:
    def __init__(self,name):
        self.name=name
        self.verts=[];self.faces=[];self.mats=[];self.smooth=[]
    def add(self,vs,fs,material,at=(0,0,0),rot=None,smooth=False):
        j=len(self.verts)
        if rot is not None:
            if isinstance(rot,tuple) or isinstance(rot,list): rot=Euler(rot).to_matrix()
            vs=[rot@Vector(v) for v in vs]
        self.verts.extend([(v[0]+at[0],v[1]+at[1],v[2]+at[2]) for v in vs])
        for i,f in enumerate(fs):
            self.faces.append(tuple(j+n for n in f))
            self.mats.append(material if type(material)!=list else material[i])
            self.smooth.append(smooth if type(smooth)!=list else smooth[i])
    def box(self,c,d,m,rot=None,b=0):
        x,y,z=(i*.5 for i in d)
        if b:
            # Eight-sided chamfer, with inset caps.
            b=min(b,x*.8,y*.8,z*.8)
            ring=[(-x+b,-y),(x-b,-y),(x,-y+b),(x,y-b),(x-b,y),(-x+b,y),(-x,y-b),(-x,-y+b)]
            return self.rings([[(u*(1-h/x),v*(1-h/y),w) for u,v in ring] for w,h in [(-z,b),(-z+b,0),(z-b,0),(z,b)]],m,c,rot)
        vs=[(u,v,w) for w in (-z,z) for u,v in [(-x,-y),(x,-y),(x,y),(-x,y)]]
        self.add(vs,[(3,2,1,0),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)],m,c,rot)
    def rings(self,rows,m,c=(0,0,0),rot=None,smooth=False,caps=True):
        n=len(rows[0])
        vs=sum(rows,[])
        fs=[(i+j,i+(j+1)%n,i+(j+1)%n+n,i+j+n) for i in range(0,len(vs)-n,n) for j in range(n)]
        sm=[smooth]*len(fs)
        if caps:
            fs.extend([tuple(reversed(range(n))),tuple(range(len(vs)-n,len(vs)))])
            sm.extend([False,False])
        self.add(vs,fs,m,c,rot,sm)
    def tube(self,a,b,r,m,n=12,r2=None,bevel=0,smooth=True):
        A=Vector(a);B=Vector(b);D=B-A
        if D.length<.00001:return
        M=D.to_track_quat('Z','Y').to_matrix()
        t=r if r2 is None else r2
        levels=[(0,r),(D.length,t)] if not bevel else [(0,r-bevel),(bevel,r),(D.length-bevel,t),(D.length,t-bevel)]
        self.rings([[(radius*cos(i*2*pi/n),radius*sin(i*2*pi/n),h) for i in range(n)] for h,radius in levels],m,A,M,smooth)
    def sphere(self,c,scale,m,n=14,v=9,rot=None):
        self.rings([[(scale[0]*cos(2*pi*i/n)*cos(t),scale[1]*sin(2*pi*i/n)*cos(t),scale[2]*sin(t)) for i in range(n)]for t in [-1.555+j*3.11/v for j in range(v+1)]],m,c,rot,True)
    def torus(self,c,r,w,m,rot=None,n=36,k=7):
        vs=[((r+w*cos(b))*cos(a),(r+w*cos(b))*sin(a),w*sin(b)) for a in [2*pi*i/n for i in range(n)] for b in [2*pi*j/k for j in range(k)]]
        def idx(i,j):return (i%n)*k+j%k
        self.add(vs,[(idx(i,j),idx(i+1,j),idx(i+1,j+1),idx(i,j+1)) for i in range(n) for j in range(k)],m,c,rot,True)
    def prism(self,profile,width,m,c=(0,0,0),rot=None):
        # Profile in the local Y/Z plane, counterclockwise viewed from +X.
        if sum(a*d-c1*b for (a,b),(c1,d) in zip(profile,profile[1:]+profile[:1]))<0:profile=list(reversed(profile))
        self.rings([[(x,y,z) for y,z in profile] for x in (-width/2,width/2)],m,c,rot)
    def text(self,txt,c,size,m,yaw=0,angle=pi/2,align='CENTER',bold=True):
        f=bpy.data.curves.new('Wayfinding','FONT')
        f.body=txt;f.align_x=align;f.align_y='CENTER';f.size=size;f.resolution_u=3
        font=Path('/usr/share/fonts/truetype/dejavu/DejaVuSansCondensed'+('-Bold' if bold else '')+'.ttf')
        if font.exists(): f.font=bpy.data.fonts.load(str(font),check_existing=True)
        o=obj('Type',f)
        dg=bpy.context.evaluated_depsgraph_get()
        me=bpy.data.meshes.new_from_object(o.evaluated_get(dg))
        self.add([p.co[:] for p in me.vertices],[p.vertices[:] for p in me.polygons if p.area>1e-12],m,c,(angle,0,yaw))
        bpy.data.objects.remove(o,do_unlink=True)
        bpy.data.curves.remove(f);bpy.data.meshes.remove(me)
    def finish(self,parent=None,pivot=(0,0,0),uv=1.):
        if not self.faces:return None
        me=bpy.data.meshes.new(self.name)
        P=Vector(pivot)
        me.from_pydata([Vector(v)-P for v in self.verts],[],self.faces)
        me.update()
        lut={m:i for i,m in enumerate(dict.fromkeys(self.mats))}
        for m in lut:me.materials.append(palette[m])
        tex=me.uv_layers.new(name='Surface').data
        for poly,m,smooth in zip(me.polygons,self.mats,self.smooth):
            poly.material_index=lut[m];poly.use_smooth=smooth
            nx,ny,nz=map(abs,poly.normal)
            a,b=(0,1) if nz>=max(nx,ny) else (1,2) if nx>ny else (0,2)
            for n in poly.loop_indices:
                v=self.verts[me.loops[n].vertex_index]
                tex[n].uv=(v[a]*uv,v[b]*uv)
        o=obj(self.name,me,parent)
        o.location=P
        return o

def actions(o,clips):
    """Key local pose deltas in seconds on named NLA tracks shared between nodes."""
    base=o.location.copy()
    rot=o.rotation_euler.copy()
    ad=o.animation_data_create()
    for name,frames in clips.items():
        a=bpy.data.actions.new(o.name+'.'+name)
        ad.action=a
        for when,position,angles in frames:
            f=round(when*30)+1
            o.location=base+Vector(position)
            o.rotation_euler=Euler(tuple(rot[i]+deg(angles[i]) for i in range(3)))
            o.keyframe_insert(data_path='location',frame=f)
            o.keyframe_insert(data_path='rotation_euler',frame=f)
        for curve in a.fcurves:
            for key in curve.keyframe_points:key.interpolation='BEZIER'
        ad.action=None
        o.location=base;o.rotation_euler=rot
        track=ad.nla_tracks.new()
        track.name=name
        track.strips.new(name,1,a)
        track.mute=True
    return o
