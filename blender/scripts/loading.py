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


def world_magazine(item):
    """Shorter travel for an operator reaching down to a chest pouch.

    All offsets are in weapon-local metres. The long first-person extraction
    travels below the camera, which would exceed the world rig's arm length.
    """
    zero=(0,0,0)
    if item==1:
        # Short, angled pistol magazine. Keep it below the heel of the grip.
        return [(0,zero,zero),(.3,zero,zero),(.47,(0,-.024,-.105),(7,0,0)),
                (.7,(-.142,-.080,-.171),(10,12,-15)),
                (.8,(-.118,-.073,-.151),(6,9,-8)),
                (.99,(0,-.016,-.077),(3,0,0)),(1.13,zero,zero)]
    if item==4:
        return [(0,zero,zero),(.35,(0,-.09,0),zero),(.64,zero,zero),
                (.9,(0,-.09,0),zero),(1.23,zero,zero)]
    return [(0,zero,zero),(.3,zero,zero),(.45,(-.012,-.036,-.118),(3,2,0)),
            (.67,(-.175,-.210,-.204),(19,10,-18)),
            (.8,(-.155,-.187,-.179),(14,8,-14)),
            (.98,(-.012,-.039,-.094),(5,1,-2)),(1.13,zero,zero)]


def support_tracks(hand,mag,slide,item):
    """Animate a glTF attachment at the operator's left palm.

    Contact windows sample the already-authored magazine or slide curves
    directly. The driver in the game solves both arm links toward this node.
    Socket.Load and Socket.Cycle are independent verification markers.
    """
    zero=(0,0,0)
    rest=(0,zero,zero)
    if item==1:
        seat=Vector((-.042,-.044,-.182))
        rotation=(14,0,3)
        cycle=Vector((-.055,-.004,.014))
        twist=(8,0,-6)
    elif item==4:
        seat=hand.location.copy()
        rotation=zero
    else:
        seat=Vector((-.043 if item!=3 else -.038,.165,-.178 if item!=3 else -.231))
        rotation=(86,-8,-5)
        cycle=Vector((-.105,.018,.034))
        twist=(9,-10,-8)

    def marker(name,parent,pos,angles):
        point=empty(name,pos-parent.location,parent)
        point.rotation_euler=Euler(tuple(deg(v) for v in angles))
        return point

    load=marker('Socket.Load',mag,seat,rotation)
    if item!=4:
        rack=marker('Socket.Cycle',slide,cycle,twist)

    def follow(label,point,first,last):
        body=point.parent
        track=next(t for t in body.animation_data.nla_tracks if t.name==label)
        curves=track.strips[0].action.fcurves
        result=[]
        for n in range(first,last+1):
            pos=body.location.copy()
            rot=body.rotation_euler.copy()
            for f in curves:
                dst=pos if f.data_path=='location' else rot
                dst[f.array_index]=f.evaluate(1+n)
            m=rot.to_matrix()
            delta=pos+m@point.location-hand.location
            angle=(m@point.rotation_euler.to_matrix()).to_euler('XYZ',point.rotation_euler)
            result.append((n/30,delta,tuple(math.degrees(v) for v in angle)))
        return result

    def transfer(label,end,empty_mag):
        if item==4:
            return follow(label,load,0,37)+[(end,zero,zero)]
        if item==1:
            out=(.13,(-.067,-.013,-.06),(9,0,-3))
            back=(1.30,(-.082,-.037,-.044),(7,-3,-3))
        else:
            out=(.13,(-.077,-.085,-.078),(41,-15,-4))
            back=(1.30,(-.102,-.134,-.049),(30,-15,-3))
        keys=[rest,out]+follow(label,load,9,34)+[back]
        if empty_mag:
            keys+=follow(label,rack,44,51)
            keys.append((1.8,(-.075,-.042,.024),(4,-11,0)) if item==1
                        else (1.8,(-.087,-.128,.014),(9,-14,-6)))
        return keys+[(end,zero,zero)]

    actions(hand,{'Reload':transfer('Reload',1.55,False),
                  'Empty Reload':transfer('Empty Reload',1.94,True)})
