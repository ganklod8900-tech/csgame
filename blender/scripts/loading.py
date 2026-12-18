"""Bake the left hand contact from actual magazine curves at 30 Hz in Blender.
The game blends one clip for both parts, without a runtime prop constraint."""
from kit import *


def transfer(mag,hand,item):
    names=['Reload','Empty Reload']
    # Grip reference in gun-local space before extraction. Pump and pistol
    # have substantially different contact pivots from the long magazines.
    if item==1:
        point=Vector((-.039,-.045,-.187))
        turn=Euler((.24,-.02,.04))
    elif item==4:
        point=hand.location.copy()
        turn=Euler((0,0,0))
    else:
        point=Vector((-.047 if item!=3 else -.04,.165,-.178 if item!=3 else -.231))
        turn=Euler((deg(86),deg(-8),deg(-5)))
    # Export a separate contact marker so the importer can verify both the
    # translation and the orientation after baking and clip optimisation.
    marker=empty('Socket.Load',point-mag.location,mag)
    marker.rotation_euler=turn
    def sample(clip):
        track=next(t for t in mag.animation_data.nla_tracks if t.name==clip)
        curves=track.strips[0].action.fcurves
        def pose(n):
            pos=mag.location.copy()
            rot=mag.rotation_euler.copy()
            for f in curves:
                dst=pos if f.data_path=='location' else rot
                dst[f.array_index]=f.evaluate(1+n)
            m=rot.to_matrix()
            offset=pos+m@marker.location-hand.location
            angle=(m@turn.to_matrix()).to_euler('XYZ',turn)
            return (n/30,offset,tuple(math.degrees(a) for a in angle))
        # The release key precedes removal. Keep the palm attached until the
        # magazine is seated, then unfold the fingers before re-gripping.
        if item==4:
            return [pose(n) for n in range(38)]
        approach=(.133,(-.057,-.018,-.075),(8,0,-3)) if item==1 else (.133,(-.058,-.082,-.068),(34,-12,0))
        return [rest,approach]+[pose(n) for n in range(9,35)]
    zero=(0,0,0)
    rest=(0,zero,zero)
    simple=sample('Reload')
    emergency=sample('Empty Reload')
    if item==4:
        retreat=[]
        rack=[]
    else:
        retreat=[(1.31,(-.069,-.017,-.055),(12,-7,2))] if item==1 else [(1.31,(-.063,-.092,-.074),(34,-12,3))]
        rack=([(1.48,(-.014,-.045,.084),(12,-8,-6)),(1.69,(-.014,-.101,.081),(12,-8,-6))]
            if item==1 else [(1.48,(-.024,-.25,.081),(12,-8,-6)),(1.69,(-.024,-.32,.081),(12,-8,-6))])
    actions(hand,{'Reload':simple+retreat+[(1.55,zero,zero)],
                  'Empty Reload':emergency+retreat+rack+[(1.94,zero,zero)]})


def stabilize(root,grip):
    """Keep the elbow toward the shoulder while the hand twists on the grip.

    The forearm has its own wrist pivot. Sample the already animated grip and
    receiver in Blender and key the compensating rotation on that bone. There
    is no scale on the mesh, including during the fast extraction frames.
    """
    tag=grip.name[-2:]
    rig=next(o for o in grip.children if o.type=='ARMATURE')
    bone=rig.pose.bones['Sleeve'+tag]
    wrist=bone.bone.head_local.copy()
    elbow=bone.bone.tail_local.copy()
    forward=elbow-wrist
    basis=bone.bone.matrix_local.to_3x3()
    api=rig.animation_data
    bone.rotation_mode='QUATERNION'
    def find(o,name):
        if not o.animation_data:return None
        return next((t.strips[0].action for t in o.animation_data.nla_tracks if t.name==name),None)
    def local(obj,action,frame):
        xyz=obj.location.copy()
        rotation=obj.rotation_euler.copy()
        if action is not None:
            for curve in action.fcurves:
                target=xyz if curve.data_path=='location' else rotation
                target[curve.array_index]=curve.evaluate(frame)
        return Matrix.LocRotScale(xyz,rotation,None)
    for track in root.animation_data.nla_tracks:
        label=track.name
        receiver=track.strips[0].action
        hand=find(grip,label)
        action=find(rig,label)
        new=action is None
        if new:action=bpy.data.actions.new('Arm'+tag+'.'+label)
        api.action=action
        prev=None
        for frame in range(1,int(receiver.frame_range[1])+1):
            gun=local(root,receiver,frame)
            arm=gun@local(grip,hand,frame)@Matrix.Translation(rig.location)
            anchor=elbow-arm@wrist
            # When the hand drops out of frame the elbow still trails it.
            anchor.y=min(anchor.y,-.105)
            anchor.z=min(anchor.z,-.055)
            direction=forward.rotation_difference(anchor).to_matrix()
            relative=arm.to_3x3().transposed()@direction
            q=(basis.transposed()@relative@basis).to_quaternion()
            if prev and q.dot(prev)<0:q.negate()
            prev=q
            bone.rotation_quaternion=q
            bone.keyframe_insert(data_path='rotation_quaternion',frame=frame,group=bone.name)
        api.action=None
        bone.rotation_quaternion=Quaternion()
        if new:
            t=api.nla_tracks.new()
            t.name=label
            t.strips.new(label,1,action)
            t.mute=True
