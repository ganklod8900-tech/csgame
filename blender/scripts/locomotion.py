"""Animation authoring. Bake a pole-constrained IK solution to Blender keys.
The game uses ordinary glTF rotation tracks, with no runtime Python dependency.
All positions are in armature space. An unrolled stride starts at first contact.
"""
from math import sqrt, sin, cos, pi
from mathutils import Vector

# Name, sample intervals, support fraction, travel in metres per full stride,
# height of the swing phase. Runtime plays the phase from travelled metres.
cycles={
    "Walk":(25,.51,1.00,.087),
    "Run":(17,.37,1.78,.19),
    "Strafe.L":(22,.49,.55,.069),
    "Strafe.R":(22,.49,.55,.069),
    "Crouch":(36,1.,0.,0.),
    "Crouch.Walk":(24,.55,.8,.058),
    "Crouch.L":(24,.53,.48,.054),
    "Crouch.R":(24,.53,.48,.054),
}

def leg(pose,side,k,target,shift,low):
    hip=Vector((k*.103,0,.87))
    knee=Vector((k*.141,.041,.496))
    ankle=Vector((k*.15,-.006,.142))
    upper=knee-hip;lower=ankle-knee
    to=target-(hip+shift)
    d=to.length
    axis=to/d
    pole=Vector((k*(.53 if low else .157),1,0))
    plane=(pole-axis*pole.dot(axis)).normalized()
    assert abs(upper.length-lower.length)<d<upper.length+lower.length,(side,d)
    along=(upper.length_squared-lower.length_squared+d*d)/(2*d)
    mid=axis*along+plane*sqrt(max(0.,upper.length_squared-along**2))
    q1=upper.rotation_difference(mid)
    q2=lower.rotation_difference(to-mid)
    pose("Thigh"+side,q1)
    pose("Calf"+side,q1.inverted()@q2)
    pose("Foot"+side,q2.inverted())

def author(name,pose,f):
    intervals,contact,stride,height=cycles[name]
    f=round(f*intervals)/intervals
    low=name.startswith("Crouch")
    sideward=1 if name.endswith(".R") else -1 if name.endswith(".L") else 0
    running=name=="Run"
    swing=sin(2*pi*f);bob=cos(4*pi*f)
    shift=Vector((.015*swing,-.158 if low else 0,-.498+.005*swing if low else -.022-.008*bob))
    goals=[]
    for k,side in [(-1,".L"),(1,".R")]:
        t=(f+(.5 if k==1 else 0.))%1.
        if t<=contact:
            # Linear stance cancels the forward velocity exactly.
            pos=(contact*.5-t)*stride
            z=0.
        else:
            u=(t-contact)/(1.-contact)
            # Cubic easing with the same velocity as stance at both ends.
            pos=stride*(-contact*.5+u*u*(3.-2.*u)-(1.-contact)*u)
            z=height*sin(u*pi)**1.35
        spread=.233 if sideward else .192 if low else .145
        target=Vector((k*spread+sideward*pos,-.006+(0 if sideward else pos),.142+z))
        hip=Vector((k*.103,0,.87))
        delta=target-hip-shift
        # A constant safety margin keeps the knee away from a singularity.
        shift.z=min(shift.z,target.z-hip.z+sqrt(max(.001,.728**2-delta.x**2-delta.y**2)))
        goals.append((side,k,target))
    pose("Root",delta=shift)
    if low:
        pose("Spine",(-16,1.5*swing,2*swing))
        pose("Head",(15,0.,-2*swing))
    else:
        pose("Spine",(-7 if running else -3,2*swing,4*swing))
        pose("Head",(5 if running else 2,-1.5*swing,-3.5*swing))
    for side,k,target in goals:
        leg(pose,side,k,target,shift,low)
        if stride:pose("Upper"+side,(k*swing*(3.6 if running else 1.8),0,0))
