"""Caldera field equipment. Centimetre-scale fittings are visual only.
The enclosing solids and traversal data remain in caldera.py.
"""
from kit import *

def palette_dock():
    mat('zircon','a6aca9',.39,.8,2)
    mat('galvanized','69787b',.53,.64,2)
    mat('polymer','1d303b',.74,.13,2)
    mat('band','754030',.68,.47,2)
    mat('vinyl','ebdfbe',.68,.08,2)
    mat('ply','c69250',.81,0.,4)
    mat('cedar','8d5b36',.79,0.,4)
    mat('crown','53814d',.88,0.,5)
    mat('blade','83a948',.84,0.,5)
    mat('stem','868049',.9,0.,4)
    mat('bark','695340',.93,0.,4)
    mat('patina','377781',.64,.12,2)
    mat('rubber','141f26',.91,0.,5)
    mat('painted','d5ac57',.59,.21,2)

def case(g,x,y,z,w,d,h,m,serial):
    """Laminated payload crates and gasketed marine transit containers."""
    b,t=g.box,g.tube
    wood=m=='wood'
    rim='band' if wood else 'polymer'
    contrast='ply' if wood else 'galvanized'
    rng=random.Random(8071+serial)
    # Shallow corrugations, a framing channel and a contrasting centre seal.
    for sign in (-1,1):
        a=y+sign*d*.5
        u=x+sign*w*.5
        rot=0 if sign<0 else pi
        for level in [.084,h-.072]:
            b((x,a,z+level),(w-.08,.104,.138),rim)
            b((u,y,z+level),(.104,d-.08,.138),rim)
        for delta in (-1,1):
            v=x+delta*(w/2-.072)
            b((v,a-.048*sign,z+h/2),(.185,.185,h+.026),rim,b=.022)
            # Recessed corner caps and tie-down holes.
            for height in (.108,h-.108):
                b((v,a-.048*sign,z+height),(.213,.213,.182),'galvanized')
                b((v,a+.064*sign,z+height),(.117,.014,.079),'rubber')
                b((v+.109*delta,a-.048*sign,z+height),(.013,.115,.08),'rubber')
            b((v,a-.048*sign,z+h+.021),(.119,.13,.015),'rubber')
        count=round((h-.28)/.211)
        for j in range(count):
            step=(h-.3)/count
            if wood:
                color=rng.choice(['ply','wood','wood','wood','cedar'])
                b((x,a,z+.15+step*(j+.5)),(w-.267,.033,step-.014),color)
            else:
                b((x,a,z+.15+step*(j+.5)),(w-.264,.05,step*.41),m)
        b((x,a+.018*sign,z+h*.71),(w-.22,.055,.045),rim)
        b((u+.018*sign,y,z+h*.71),(.055,d-.22,.045),rim)
        # Reinforced side panel with handhold, direction arrows and paint mask.
        for j in range(-2,3):
            b((u,y+j*(d-.25)/5,z+h*.49),(.068,.064,h-.259),contrast if wood else m)
        b((u+.04*sign,y,z+h*.55),(.031,.57,.234),rim)
        b((u+.061*sign,y,z+h*.55),(.022,.46,.15),'rubber')
        b((u+.079*sign,y,z+h*.585),(.064,.35,.072),'galvanized')
        b((u+.052*sign,y,z+h*.79),(.024,d*.31,.112),'signal')
        for j in (-1,0,1):
            b((u+.068*sign,y+j*.088,z+h*.79),(.009,.038,.103),'charcoal',(-.42,0,0))
        # A small asymmetric delivery manifest and a machine-readable looking tag.
        bx=x+sign*w*.035
        span=min(.876,w*.375)
        b((bx,a+sign*.051,z+h*.523),(span+.036,.043,.319),'polymer')
        b((bx,a+sign*.077,z+h*.523),(span,.018,.286),'vinyl')
        b((bx,a+sign*.089,z+h*.603 if h<1.4 else z+h*.523+.096),(span-.025,.008,.036),'oxide' if wood else 'sea')
        g.text(f'T{(serial+16):02}',(bx+sign*.154,a+sign*.093,z+h*.523-.022),.229,'vent',rot)
        bx-=sign*.087
        for j in range(9):
            width=(.008,.022,.01,.015)[(serial+j*5)%4]
            b((bx-sign*j*.028,a+sign*.093,z+h*.518-.017),(width,.008,.114),'vent')
        # Over-centre clasps and protecting rails.
        for delta in (-1,1):
            v=x+delta*w*.304
            b((v,a+sign*.021,z+h*.5),(.089,.058,h-.12),rim)
            b((v,a+sign*.061,z+h*.708),(.171,.049,.274),'polymer')
            b((v,a+sign*.093,z+h*.712),(.124,.047,.202),'zircon')
            b((v,a+sign*.121,z+h*.69),(.083,.02,.108),'charcoal')
            t((v-.075,a+sign*.127,z+h*.76),(v+.075,a+sign*.127,z+h*.76),.024,'steel',6)
            b((v,a+sign*.064,z+.226),(.134,.039,.101),'galvanized')
            for height in (.26,h-.24):
                t((v,a+sign*.042,z+height),(v,a+sign*.066,z+height),.023,'zircon',6)
            b((v,a+sign*.062,z+h-.077),(.181,.068,.109),'painted' if wood else 'steel')
        for delta in (-1,1):
            v=x+delta*(w/2-.302)
            for i in range(2):
                vx=v+(i-.5)*.094
                b((vx,a+sign*.041,z+h*.465),(.038,.015,.121),'polymer')
                pts=[(vx+q,a+sign*.051,z+h*.465+r) for q,r in [(-.039,.05),(.039,.05),(0,.106)]]
                g.add(pts,[(0,1,2)] if sign<0 else [(2,1,0)],'polymer')
        # Deliberately irregular areas of exposed primer on the loading edges.
        for _ in range(10):
            q=rng.uniform(-.45,.45)*w
            v=rng.uniform(.02,.117)
            b((x+q,a+sign*.054,z+h-rng.uniform(.027,.058)),(v,.006,rng.uniform(.004,.013)),'galvanized')
    for sign in (-1,1):
        b((x+sign*w*.304,y,z+h),(.09,d+.04,.041),rim)
        b((x,y+sign*(.5*d-.073),z+h),(w-.17,.15,.031),rim)
    if wood:
        for j in range(-2,3):
            b((x+j*w*.106,y,z+h),(w*.102,d-.28,.019),'wood' if j%2 else 'ply')
    else:
        b((x,y,z+h),(.42,d*.64,.024),'charcoal')
        for j in range(4):
            b((x,y+(j-1.5)*d*.114,z+h+.018),(.29,.07,.014),'galvanized')

def palm(g,x,y,z,h):
    """A wind-bent trunk and compound pinnate fronds with a continuous midrib."""
    rng=random.Random(50+int(10*(x-y)))
    wind=Vector((rng.uniform(.026,.136),rng.uniform(-.04,.08),0))
    up=Vector((0,0,1))
    origin=Vector((x,y,z))
    def at(u):return origin+h*(wind*(u*u)+up*u)
    # Two rings per scar, shared smoothly along the trunk.
    def ring(u,r):
        return [tuple(at(u)+Vector((cos(j*pi*.25),sin(j*pi*.25),0))*r*h) for j in range(8)]
    rings=[ring(0,.033)]
    for j in range(13):
        v=(j+1)/13
        radius=.023-.010*v
        rings.extend([ring(v-.014,radius),ring(v,radius*1.27)])
    g.rings(rings,'bark',smooth=True)
    center=at(1.)
    g.tube(at(.947),at(1.052),.02*h,'stem',9,.012*h)
    for j in range(13):
        heading=j*2.4+rng.uniform(-.13,.13)
        direction=Vector((cos(heading),sin(heading),0))
        transverse=Vector((-sin(heading),cos(heading),0))
        sidewind=wind*1.46
        length=.228+.018*j+rng.uniform(-.043,.039)
        bend=.149+.035*j
        lift=rng.uniform(.283,.376)
        def mid(q):
            return center+h*(length*direction*q+sidewind*q*q+up*(lift*q-bend*q*q))
        # Two-sided foliage is handled by the Tide material shader.
        count=14 if h<8 else 10
        color=['blade','leaf','crown','green'][min(3,j//3)]
        ribs=[]
        for i in range(count+1):
            q=i/count
            # A narrow central leaf mass preserves coverage in the distance.
            w=(.003+.014*sin(pi*q))*h
            ribs.extend([mid(q)-transverse*w,mid(q)+transverse*w])
        g.add(ribs,[(2*i,2*i+2,2*i+3,2*i+1) for i in range(count)],color)
        for i in range(count):
            q=(i+.31)/count
            w=h*(.011+.062*sin(pi*q)**.81)*rng.uniform(.78,1.06)
            for sign in (-1,1):
                base=mid(q)
                offset=(transverse*sign+direction*.66-up*rng.uniform(.68,1.06))*w
                tip=base+offset+sidewind*.24*w
                ridge=base+offset*.56+up*.19*w
                f=[mid(q-.047),mid(q+.046),ridge+direction*.010*h,tip,ridge-direction*.009*h]
                g.add(f,[(0,1,2),(0,2,4),(4,2,3)] if sign>0 else [(0,2,1),(0,4,2),(4,3,2)],
                      color if rng.random()<.78 else 'crown')

def barrier(g,x,y):
    b,t=g.box,g.tube
    for k in (-1,1):
        yy=y+.709*k
        b((x,yy,.36),(3.33,.032,.338),'basalt')
        b((x,yy+.024*k,.35),(3.31,.024,.254),'signal')
        for i in range(-4,5):
            b((x+i*.36,yy+.04*k,.35),(.16,.013,.245),'charcoal',(0,-.42*k,0))
        for e in (-1,1):
            t((x+e*1.32,yy-.042*k,.849),(x+e*1.32,yy+.039*k,.849),.058,'galvanized',8)
            t((x+e*1.32,yy+.039*k,.849),(x+e*1.32,yy+.045*k,.849),.033,'vent',8)
            b((x+e*1.673,y,.634),(.146,1.44,1.08),'concrete',b=.024)
            b((x+e*1.672,yy+.024*k,.855),(.08,.014,.219),'oxide')
        b((x,yy+.01*k,1.132),(3.33,.065,.067),'pearl')

def facade(g,x,y,k,side,h,col):
    b,t=g.box,g.tube
    inner=x-5.5*k
    yaw=-k*pi/2
    door=y+3.8*side
    # Stamped steel service hatch, access panel and a waterproof kick plate.
    for sign in (-1,1):
        b((inner-k*.286,door+.59*sign,2.09),(.044,.067,.64),'polymer')
        b((inner-k*.285,door,2.09+.29*sign),(.045,1.21,.053),'polymer')
        for z0 in [.32,2.41]:
            b((inner-k*.28,door+.805*sign,z0),(.13,.108,.21),'galvanized')
    b((inner-k*.272,door,.29),(.048,1.56,.37),'galvanized')
    for j in range(9):
        b((inner-k*.303,door+(j-4)*.134,.29),(.023,.045,.197),'charcoal')
    b((inner-k*.276,door+.37,1.16),(.054,.48,.183),'polymer')
    b((inner-k*.32,door+.37,1.16),(.055,.31,.037),'zircon')
    yy=door-1.38*side
    b((inner-k*.084,yy,1.33),(.171,.34,.55),'galvanized',b=.035)
    b((inner-k*.18,yy,1.33),(.042,.254,.434),'vent')
    b((inner-k*.208,yy,1.43),(.021,.192,.081),'indicator')
    for i in range(3):
        b((inner-k*.209,yy,1.326-.054*i),(.025,.129,.02),'steel')
    g.text('07',(inner-k*.275,door,1.583),.324,'vinyl',yaw)
    # Conduit brackets give the long pipe runs scale and contact points.
    for i in range(-3,4):
        v=y+1.94*i
        b((inner-k*.12,v,3.56),(.233,.124,.53),'galvanized')
        for z0 in [3.43,3.69]:
            t((inner-k*.16,v-.042,z0),(inner-k*.16,v+.042,z0),.092,'charcoal',9)
    for sign in (-1,1):
        yy=y+6.54*sign
        b((inner-k*.057,yy,1.71),(.149,.578,3.37),'concrete')
        b((inner-k*.093,yy,3.03),(.208,.62,.283),'signal')
        t((inner-k*.187,yy,.096),(inner-k*.187,yy,3.39),.092,'galvanized',10)
        for z0 in (.16,.41,1.54,2.95):
            t((inner-k*.187,yy,z0),(inner-k*.187,yy,z0+.104),.122,'polymer',9)
        for z0 in (h+.72,h+2.44):
            b((inner-k*.036,y+sign*5.34,z0),(.35,.35,.16),'steel')
        # Insulated cable landing on matching posts, above the parapet.
        b((inner-k*.06,yy,h+1.72),(.14,.18,2.1),'steel')
        b((inner-k*.065,yy,h+2.79),(.2,.21,.088),'signal')
    # Filled and recessed panes break up the repeating mirrored strip.
    for j in range(9):
        yy=y+(j-4)*1.51
        if (j+k+side)%4==0:
            b((inner-k*.137,yy,5.046),(.036,1.401,1.134),'patina')
            for i in range(6):
                b((inner-k*.158,yy,4.598+i*.17),(.11,1.398,.07),'deep',rot=(0,.24*k,0))
        else:
            b((inner-k*.174,yy,5.35),(.021,1.453,.043),'charcoal')
    b((inner-k*.051,y,4.23),(.315,13.94,.177),'polymer')
def landing(g,k,y,side):
    """Insulated rooftop take-off for each span of the suspended bundle."""
    x=k*6.64
    roof=7.85+1.65*(k==side)
    g.box((x,y,roof),(.47,.61,.31),'charcoal',b=.025)
    g.tube((x,y,roof),(x,y,10.55),.084,'galvanized',10)
    g.tube((x,y,10.49),(x,y,10.61),.111,'signal',10)
    for h in (9.86,10.18,10.41):
        g.tube((x,y,h),(6.22*k,y,h),.052,'charcoal',8)
        for i in range(3):
            t=(6.24+.066*i)*k
            g.tube((t,y,h),(t+.045*k,y,h),.091,'pearl',8)
    return x,y

def machinery(motors):
    """One shared NLA cycle with independent pivots and integral turns.
    Separating this moving set preserves the static map's occlusion partitions.
    """
    def rotate(part,turns):
        bpy.context.scene.frame_end=181
        data=part.animation_data_create()
        a=bpy.data.actions.new(part.name+'-drive')
        data.action=a
        for f in [1,181]:
            part.rotation_euler.x=0. if f==1 else 2*pi*turns
            part.keyframe_insert(data_path='rotation_euler',index=0,frame=f)
        for fc in a.fcurves:
            for p in fc.keyframe_points:p.interpolation='LINEAR'
        data.action=None;part.rotation_euler.x=0.
        track=data.nla_tracks.new();track.name='Current'
        track.strips.new('Current',1,a);track.mute=True

    for i,(x,y,z) in enumerate(motors):
        g=Mesh(f'Turbine_{i:02}')
        for j in range(3):
            a=i+j*2*pi/3
            g.prism([(-.29,0),(.29,0),(.48,3),(.12,8.2),(-.1,8.6),(-.36,3)],.24,'foam',rot=(a,0,0))
            g.prism([(-.16,7.65),(.15,7.65),(.122,8.18),(-.135,8.18)],.26,'oxide',rot=(a,0,0))
        g.tube((-.58,0,0),(.39,0,0),.29,'pearl',18,.81)
        part=g.finish(uv=.36);part.location=(x,y,z)
        rotate(part,1+int(i%3==0))
    for k in (-1,1):
        for side in (-1,1):
            g=Mesh(f'Intake_{k}_{side}')
            for j in range(11):
                angle=j*pi*2/11
                g.prism([(.18,-.066),(.68,-.128),(1.257,-.048),(1.303,.246),
                         (1.13,.275),(.53,.14),(.19,.134)],.05,'steel',rot=(angle,0,0))
                g.prism([(1.122,-.059),(1.172,-.056),(1.21,.247),(1.161,.257)],.053,'signal',rot=(angle,0,0))
            g.tube((-.082,0,0),(.075,0,0),.221,'galvanized',20)
            part=g.finish(uv=.38)
            part.location=(k*6.21,side*(15-3.26),2.07)
            rotate(part,(5+side)*k)
    from harbour import launch
    launch()
    save('props/caldera_drive')
    export('models/caldera_drive',True)
