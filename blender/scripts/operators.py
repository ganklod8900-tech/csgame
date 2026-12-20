"""Tide operators. Deformable segmented suits with articulated joints.
Local +Y is forward; all outfits share bone names and socket coordinates.
"""
from kit import *
from arsenal import colors
import fieldkit as tailoring
import locomotion
import contact
from math import sqrt
teams=['sounder','cinder']
identification={'visor','visor_glint','paintstripe','accent','eye','idcloth','logo','stencil'}

def shade(suit):
    contact.bake(suit,radius=.082,rays=24,strength=.52,by_bone=True,protected=identification)

def costume(team):
    colors()
    tailoring.palette(team)
    mat('uniform','344d60' if team==0 else '604536',.78,0.,5)
    mat('panel','23516b' if team==0 else 'ac472b',.61,.15,5)
    mat('accent','26cbcb' if team==0 else 'f88732',.36,.27,2)
    mat('plate','152c41' if team==0 else '482b29',.45,.39,2)
    mat('eye','65dfef' if team==0 else 'ffbf61',.19,.62,0,.35)
    mat('fabric','597887' if team==0 else 'ac7c5e',.92,0,5)
    mat('logo','f3e6c9',.5,.12,2)

def make_armature():
    data=bpy.data.armatures.new('Tide Skeleton')
    rig=obj('Operator',data)
    bpy.context.view_layer.objects.active=rig
    rig.select_set(True);bpy.ops.object.mode_set(mode='EDIT')
    def bone(name,head,tail,parent=None):
        b=data.edit_bones.new(name);b.head=head;b.tail=tail
        if parent:b.parent=data.edit_bones[parent]
    bone('Root',(0,0,0),(0,0,.24))
    bone('Pelvis',(0,0,.855),(0,0,.991),'Root')
    bone('Spine',(0,0,.991),(0,.018,1.223),'Pelvis')
    bone('Chest',(0,.018,1.223),(0,.031,1.446),'Spine')
    bone('Neck',(0,.031,1.446),(0,.051,1.525),'Chest')
    bone('Head',(0,.051,1.525),(0,.059,1.754),'Neck')
    for k,side in [(1,'.R'),(-1,'.L')]:
        bone('Thigh'+side,(k*.103,0,.87),(k*.141,.041,.496),'Pelvis')
        bone('Calf'+side,(k*.141,.041,.496),(k*.15,-.006,.142),'Thigh'+side)
        bone('Foot'+side,(k*.15,-.006,.142),(k*.15,.159,.092),'Calf'+side)
        a,b,c=arm(k)
        bone('Upper'+side,a,b,'Chest');bone('Forearm'+side,b,c,'Upper'+side)
        bone('Hand'+side,c,(c[0],c[1]+.075,c[2]),'Forearm'+side)
    bone('Weapon',(.117,.289,1.341),(.117,.471,1.341),'Hand.R')
    bpy.ops.object.mode_set(mode='OBJECT')
    return rig
def arm(k):
    return [Vector(q) for q in [(k*.219,.021,1.372),(.315,.111,1.105) if k>0 else (-.204,.275,1.144),(.136,.282,1.257) if k>0 else (.084,.555,1.279)]]
def make_suit(rig,team,hi):
    g=Mesh('Sounder' if not team else 'Cinder')
    groups={};idx=0
    def bind(name):
        nonlocal idx
        groups.setdefault(name,[]).extend(range(idx,len(g.verts)));idx=len(g.verts)
    tailoring.waist(g,team,hi)
    bind('Pelvis')
    tailoring.spine(g,hi)
    bind('Spine')
    tailoring.carrier(g,team,hi)
    bind('Chest')
    tailoring.collar(g,hi)
    bind('Neck')
    tailoring.head(g,team,hi)
    bind('Head')
    for k,side in [(-1,'.L'),(1,'.R')]:
        hip=Vector((k*.103,0,.87));knee=Vector((k*.141,.041,.496));heel=Vector((k*.15,-.006,.142))
        tailoring.thigh(g,hip,knee,k,hi)
        bind('Thigh'+side)
        tailoring.shin(g,knee,heel,k,hi)
        bind('Calf'+side)
        tailoring.boot(g,k,hi)
        bind('Foot'+side)
        a,m,c=arm(k)
        tailoring.upper(g,a,m,k,team,hi)
        bind('Upper'+side)
        tailoring.forearm(g,m,c,k,hi)
        bind('Forearm'+side)
        tailoring.glove(g,c,k,hi)
        bind('Hand'+side)
    suit=g.finish(rig,uv=2.7)
    # The rigid plates are single-influence. A narrow transition on the
    # deformable undersuit shares weights around the joints.
    for name in groups:suit.vertex_groups.new(name=name)
    for name,ids in groups.items():
        group=suit.vertex_groups[name]
        group.add(ids,1.,'REPLACE')
        if name.startswith(('Calf','Forearm','Thigh','Upper')):
            bone=rig.data.bones[name]
            near=[i for i in ids if (suit.data.vertices[i].co-bone.head_local).length<.085]
            if near:
                group.add(near,.74,'REPLACE')
                suit.vertex_groups[bone.parent.name].add(near,.26,'REPLACE')
    mod=suit.modifiers.new('Uniform skin','ARMATURE');mod.object=rig
    return suit

def animate(rig):
    ad=rig.animation_data_create()
    bones=rig.pose.bones
    for pb in bones:pb.rotation_mode='QUATERNION'
    def clip(name,duration,keys):
        act=bpy.data.actions.new('Operator.'+name);ad.action=act
        for step in range(keys):
            f=step/(keys-1)
            a=sin(2*pi*f);lift=abs(a);pulse=sin(f*pi)
            frame=1+round(f*30*duration)
            def pose(id,angles=(0,0,0),delta=(0,0,0)):
                bone=bones[id]
                basis=bone.bone.matrix_local.to_3x3()
                rotation=angles.to_matrix() if isinstance(angles,Quaternion) else Euler(tuple(deg(v)for v in angles)).to_matrix()
                bone.rotation_quaternion=(basis.inverted()@rotation@basis).to_quaternion()
                bone.location=basis.inverted()@Vector(delta)
                bone.keyframe_insert(data_path='rotation_quaternion',frame=frame,group=id)
                bone.keyframe_insert(data_path='location',frame=frame,group=id)
            if name in locomotion.cycles:
                locomotion.author(name,pose,f)
            elif name=='Idle':
                pose('Spine',(1.16*a,0,0))
                pose('Head',(-.78*a,0.,1.48*a))
            elif name=='Jump':
                pose('Spine',(-11*pulse,0,0))
                for side,v in [('.L',1.),('.R',.53)]:
                    pose('Thigh'+side,(53*v*pulse,0,0));pose('Calf'+side,(-76*v*pulse,0,0));pose('Foot'+side,(21*v*pulse,0.,0.))
            elif name=='Fire':
                pose('Chest',(5*pulse,0,0),(0,-.024*pulse,0));pose('Head',(-4*pulse,0,0))
            elif name=='Reload':
                pose('Chest',(-7*pulse,2*pulse,-13*pulse))
                pose('Forearm.L',(-44*pulse,21*pulse,16*pulse))
                pose('Upper.R',(22*pulse,0,2*pulse))
            elif name=='Switch':
                for side in ['.L','.R']:pose('Upper'+side,(-57*pulse,0,0))
            elif name=='Hurt':
                pose('Chest',(10*pulse,8*pulse,5*pulse));pose('Head',(6*pulse,4*pulse,0))
            elif name=='Death':
                q=min(f*1.26,1.);angle=q*q*86
                pose('Root',(angle,0,0),(.05*q,-.18*q,.145*q))
                pose('Chest',(3*q,-8*q,0))
                pose('Head',(-7*q,16*q,-34*q))
                for side,v in [('.L',1),('.R',-1)]:
                    pose('Upper'+side,(-46*q,-32*q*v,0));pose('Forearm'+side,(-27*q,0,0))
                    pose('Thigh'+side,(10*q,13*v*q,0));pose('Calf'+side,(-18*q,0,0))
        ad.action=None
        for pb in bones:pb.matrix_basis=Matrix.Identity(4)
        track=ad.nla_tracks.new();track.name=name;track.strips.new(name,1,act);track.mute=True
    for name,(count,*_) in locomotion.cycles.items():clip(name,count/30,count+1)
    for name,time,frames in [('Idle',1.8,9),('Jump',.62,7),('Fire',.18,4),('Reload',1.55,9),('Switch',.36,5),('Hurt',.3,6),('Death',.91,12)]:
        clip(name,time,frames)
def build():
    for team,name in enumerate(teams):
        for hi in [True,False]:
            reset();costume(team)
            rig=make_armature()
            shade(make_suit(rig,team,hi))
            animate(rig)
            key=name if hi else name+'_lod'
            save('characters/'+key)
            export('models/'+key,True)
