"""First-person forearm and ten articulated phalanges per hand."""
from kit import *

def bind(root,g,side,elbow,wrist,center,groups,weapon,console=False):
    tag='.L' if side<0 else '.R'
    mount=empty('Grip'+tag,center,root)
    rig=obj('GloveRig'+tag,bpy.data.armatures.new('Sleeve'+tag),mount)
    # Model-space coordinates keep skinned vertices and bind pose in the same space.
    rig.location=-center
    bpy.ops.object.select_all(action='DESELECT')
    bpy.context.view_layer.objects.active=rig
    rig.select_set(True)
    bpy.ops.object.mode_set(mode='EDIT')
    def bone(name,a,b,parent=None):
        o=rig.data.edit_bones.new(name+tag)
        o.head=a; o.tail=b
        if parent:o.parent=rig.data.edit_bones[parent+tag]
    bone('Sleeve',wrist,elbow)
    bone('Palm',wrist,center)
    for i,(a,b,c,_,_) in enumerate(groups[2:]):
        bone('Digit'+str(i),a,b,'Palm')
        bone('Tip'+str(i),b,c,'Digit'+str(i))
    bpy.ops.object.mode_set(mode='OBJECT')
    mesh=g.finish(rig,uv=5)
    def weight(id,vertices):
        group=mesh.vertex_groups.new(name=id+tag)
        group.add(list(vertices),1.,'REPLACE')
        return group
    sleeve=weight('Sleeve',groups[0])
    palm=weight('Palm',groups[1])
    for i,(_,_,_,proximal,distal) in enumerate(groups[2:]):
        finger=weight('Digit'+str(i),proximal)
        tip=weight('Tip'+str(i),distal)
        seam=[j for j in distal if (mesh.data.vertices[j].co-groups[2+i][1]).length<.015]
        if seam:
            tip.add(seam,.71,'REPLACE')
            finger.add(seam,.29,'REPLACE')
    mod=mesh.modifiers.new('Skin gloves','ARMATURE')
    mod.object=rig
    api=rig.animation_data_create()
    def gesture(name,times):
        action=bpy.data.actions.new('Glove'+tag+'.'+name)
        api.action=action
        for when,pull,open_hand in times:
            for i in range(5):
                angle=open_hand*(12+i*1.4) if i!=4 else open_hand*-8
                if i==0 and side>0:angle+=pull*16
                for bone,power in [('Digit',.61),('Tip',.97)]:
                    pb=rig.pose.bones[bone+str(i)+tag]
                    basis=pb.bone.matrix_local.to_3x3()
                    axis='Y' if side<0 else 'Z'
                    if console:
                        angle=-side*pull*6.0 if i==4 else 0
                        axis='Z'
                    motion=Matrix.Rotation(deg(angle*power),3,axis)
                    pb.rotation_mode='QUATERNION'
                    pb.rotation_quaternion=(basis.inverted()@motion@basis).to_quaternion()
                    pb.keyframe_insert(data_path='rotation_quaternion',frame=round(when*30)+1,group=pb.name)
        api.action=None
        track=api.nla_tracks.new()
        track.name=name
        track.strips.new(name,1,action)
        track.mute=True
    if console:
        for name in ['Pair','Reset']:
            cue=.433 if (name=='Pair') == (side>0) else .9
            gesture(name,[(0,0,0),(cue-.133,0,0),(cue,1,0),(cue+.267,1,0),
                          (cue+.4,0,0),(2.3,0,0),(2.43,1,0),(2.66,1,0),(2.8,0,0),(3,0,0)])
        return mount
    if side>0:
        gesture('Fire',[(0,0,0),(.04,1,0),(.14,.42,0),(.2,0,0)] if weapon else [(0,0,0),(.14,0,.42),(.3,0,.93),(.54,0,0)])
    else:
        for label,duration in [('Reload',1.55),('Empty Reload',1.94)]:
            gesture(label,[(0,0,0),(.14,0,.94),(.29,0,.12),(.78,0,.07),(1.13,0,.14),(1.25,0,1.),(duration,0,0)])
    gesture('Inspect',[(0,0,0),(.56,0,.56),(1.3,0,.31),(2.34,0,0)])
    return mount
