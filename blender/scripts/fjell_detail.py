"""Fjell 12, surface detail and skyline for the mountain relay.

The Stage owns every gameplay volume. Facades, roof equipment, telemetry
arrays and the tramway add no independent cover inside the playable area.
"""
from math import pi, sin, cos, atan2, ceil, radians
from random import Random

from kit import Mesh, Vector, Matrix, bpy, bmesh, mat, actions, reset, save, export
from fjell import Stage, WINGS, CARGO, layout, colors

TAU=2*pi


def palette():
    colors()
    for name,rgb,rough,metal,layer in [
        ("frost","dae4e7",.77,.1,1), ("rime","a4bcc7",.75,.13,1),
        ("icecap","f2f5f0",.89,.03,1), ("drift","c8d5da",.83,.04,1),
        ("ridge","435666",.94,.05,3), ("basalt","374250",.95,.03,3),
        ("rock","637483",.97,.01,3), ("shale","87949e",.91,.05,3),
        ("mist","a6bace",.92,.01,1), ("rail","364556",.48,.6,2),
        ("gasket","151c26",.7,.17,2), ("spruce","506455",.91,.0,3),
        ("turbine","99adb6",.33,.75,2), ("strand","435b68",.28,.82,2),
        ("cedar","896045",.85,.03,4), ("birch","d3a16a",.8,.06,4),
        ("mica","567a89",.33,.42,2), ("spray","d4dfdf",.41,.24,2),
        ("saffron","df8424",.56,.34,2), ("oxide","99432e",.61,.32,2),
        ("red","db4022",.51,.12,2), ("cerulean","236589",.63,.18,2),
        ("mirror","335369",.17,.33,0), ("ocean","40627b",.15,.48,0),
        ("paint","fff6ce",.87,.01,2), ("haze","a4afba",.9,.03,3)
    ]:
        mat(name,rgb,rough,metal,layer)
    mat("amber","ffa343",.48,.04,0,1.9)
    mat("beacon","ff4812",.37,.18,0,3.1)


class Facade:
    """Wall-space distance along the face, height and distance outwards."""
    def __init__(self,g,x,y,w,d,face):
        self.g=g
        self.a=face*pi/2
        self.u,self.v=round(cos(self.a)),round(sin(self.a))
        self.width=w if face%2==0 else d
        h=(d if face%2==0 else w)*.5
        self.x,self.y=x+h*self.v,y-h*self.u

    def p(self,u,z,out=0):
        return (self.x+self.u*u+self.v*out,self.y+self.v*u-self.u*out,z)

    def box(self,u,z,out,w,h,d,m,tilt=0,b=0):
        self.g.box(self.p(u,z,out),(w,d,h),m,(0,tilt,self.a),b=b)

    def label(self,text,u,z,out,size,m):
        self.g.text(text,self.p(u,z,out),size,m,yaw=self.a)

    def line(self,x,z,u,v,out,r,m,n=7):
        self.g.tube(self.p(x,z,out),self.p(u,v,out),r,m,n)


def arrow(f,u,z,s,side,color,out=.095):
    f.box(u,z,out,s,.17*s,.012,color)
    for k in (-1,1):
        f.box(u+side*.37*s,z+k*.157*s,out+.002,.57*s,.17*s,.014,color,k*side*pi/4)


def access(f,u,number,color):
    b=f.box
    b(u,1.23,.031,1.54,2.46,.09,"gasket")
    b(u,1.17,.083,1.37,2.34,.048,"rail")
    b(u,1.14,.114,1.17,2.28,.04,color)
    for bottom in (.19,.37):
        b(u,bottom,.149,1.11,.13,.018,"zinco")
    b(u,1.65,.142,.81,.54,.04,"ink")
    b(u,1.65,.166,.72,.45,.024,"mirror")
    b(u-.33,1.65,.184,.027,.44,.012,"turbine")
    b(u+.39,1.05,.149,.12,.26,.035,"gasket")
    b(u+.31,1.07,.191,.225,.044,.052,"turbine")
    b(u,2.53,.105,1.76,.105,.28,"rail")
    b(u,2.6,.125,1.74,.053,.27,"frost")
    b(u,2.478,.17,.91,.038,.051,"warm" if number%2 else "glacier")
    b(u+.9,1.33,.061,.21,.4,.09,"ink")
    b(u+.9,1.41,.108,.15,.115,.011,"glacier")
    for i in range(3):
        b(u+.9,1.23+i*.037,.109,.13,.01,.01,"zinco")


def facade(f,h,color,idx,side,rng):
    b=f.box
    w=f.width
    upright=(color=="timber" or idx in (0,2,6,8,12))
    trim="rail" if color!="slate" else "zinco"
    # Cast plinth, drip line and standing-seam cladding.
    b(0,.215,.021,w,.43,.066,"gneiss")
    b(0,.441,.038,w,.057,.094,"strand")
    b(0,h-.18,.037,w,.29,.091,trim)
    b(0,h-.34,.072,w,.045,.044,"turbine")
    if upright:
        step=w/ceil(w/(.23 if color=="timber" else .53))
        for i in range(1,round(w/step)):
            b(-w*.5+i*step,h*.5+.054,.004,.033,h-.8,.035,
              "cedar" if color=="timber" else color)
    else:
        for j in range(1,int((h-.8)/.56)+1):
            b(0,.42+j*.56,.006,w,.018,.019,"mica" if color=="snow" else trim)
    for k in (-1,1):
        b(k*(w/2-.064),h*.5,.038,.126,h,.088,trim)
    # Long strips of insulated glazing with compression seals, flashing and sill.
    if h>=4.25 and not (idx==0 and side==3):
        cut=w*.82
        top=h-1.13
        b(0,top,.038,cut+.16,1.22,.095,"ink")
        count=max(2,round(cut/1.39))
        for i in range(count):
            u=cut*((i+.5)/count-.5)
            glass=rng.choice(["mirror","ocean","mirror","dusk"])
            b(u,top,.092,cut/count-.077,1.036,.038,glass)
            b(u,top+.31,.115,cut/count-.084,.032,.02,"rail")
            if (idx+side+i*7)%13==0:
                b(u,top+.39,.124,cut/count-.11,.09,.014,"warm")
        b(0,top-.62,.102,cut+.25,.072,.221,"zinco")
        b(0,top-.573,.133,cut+.17,.042,.159,"snow")
    if idx==0 and side==3:
        # Freight yard landmark. Normal points west. North is left from spawn.
        b(0,3.8,.066,w-.31,1.61,.131,"ink")
        b(-3.22,3.8,.143,.84,1.61,.037,"rescue")
        f.label("12",-3.22,3.78,.17,.62,"gasket")
        f.label("F J E L L",-.43,3.93,.143,1.38,"snow")
        f.label("T E L E M E T R Y    /    1 2",-.43,3.30,.16,.249,"frost")
        for j in range(4):
            b(2.04+j*.355,3.795,.144,.173,1.53,.03,"arctic" if j<3 else "vermilion",-.36)
        for k,c,letter in [(-1,"cerulean","A"),(1,"vermilion","B")]:
            b(k*2.82,1.73,.062,1.47,1.62,.081,c)
            f.label(letter,2.82*k,1.93,.114,1.13,"snow")
            arrow(f,k*2.82,1.28,.69,k,"snow",.12)
        access(f,0,idx,"arctic")
    elif idx==7 and side==1:
        b(0,1.75,.05,w-.24,1.32,.09,"oxide")
        f.label("SUMMIT   /   12",0,1.84,.11,.685,"snow")
        f.label("O B S E R V A T O R Y",0,1.43,.114,.235,"paint")
    elif (idx+side)%4==0 and w>3.7:
        access(f,-w*.16,idx,"arctic" if color=="snow" else "zinco")
    elif (idx*7+side)%3==0 and w>4.2:
        u=w*.13
        width=min(4.,w*.59)
        b(u,1.34,.035,width+.19,2.68,.088,"ink")
        for row in range(14):
            b(u,.103+row*.181,.086,width,.165,.03,"zinco" if row!=4 else "rescue")
        b(u,2.647,.111,width+.29,.18,.215,"rail")
        b(u,2.75,.132,width+.3,.062,.27,"snow")
        for k in (-1,1):
            b(u+k*width*.5,1.31,.114,.105,2.63,.105,"rail")
    else:
        u=-w*.224
        width=min(1.32,w*.38)
        b(u,1.1,.035,width+.16,.89,.12,"rail")
        b(u,1.1,.109,width,.76,.034,"gasket")
        for j in range(8):
            b(u,.78+j*.09,.154,width+.01,.042,.092,"turbine")
        for i in range(2):
            x=w*.33+.14*i
            f.line(x,.11,x,h-.48,.077,.047,"zinco" if i else "rail")
            for z in (.55,2.38,h-.67):
                b(x,z,.077,.17,.064,.136,"turbine")

def buildings(stage):
    rng=Random(78)
    roof=stage.group("Heat exchangers")
    for i,(x,y,w,d,h,m) in enumerate(WINGS):
        g=stage.group("Station wings")
        for side in range(4):
            facade(Facade(g,x,y,w,d,side),h,m,i,side,rng)
        g.box((x,y,h+.048),(w+.29,d+.29,.135),"rail")
        g.box((x,y,h+.155),(w+.31,d+.32,.155),"snow",b=.055)
        if i in (14,15,8):continue
        # Air-handling units and exhausts on metal supports.
        cx=x+min(w*.2,1.43)*(-1)**i
        z=h+.52
        roof.box((cx,y,z), (1.45,1.07,.71),"zinco")
        roof.box((cx,y,z+.37), (1.5,1.12,.064),"slate")
        roof.box((cx,y,z+.424), (1.47,1.13,.067),"frost")
        for k in (-1,1):
            roof.box((cx,y+.539*k,z+.018),(1.27,.05,.48),"ink")
            for j in range(4):
                roof.box((cx,y+.576*k,z-.14+.105*j),(1.3,.057,.044),"turbine")
        for j in range(1+(i%2)):
            xx=2*x-cx+.38*j
            roof.tube((xx,y,h+.2),(xx,y,h+1.14+.28*j),.125,"zinco",10)
            roof.tube((xx,y,h+1.08+.28*j),(xx,y,h+1.23+.28*j),.185,"rail",10)
        if i in (0,7,2,9,11):
            mast(roof,2*x-cx,y+d*.32,h+.14,2.5+i%3)
    # Suspended walkway across mid, integrated into the east wing.
    g=stage.group("Observation bridge")
    g.box((4.1,4.9,6.847),(7.39,3.73,.2),"frost")
    for side in (0,2):
        f=Facade(g,4.1,4.9,7.15,3.45,side)
        f.box(0,5.68,.02,6.98,1.44,.095,"ink")
        for j in range(-2,3):
            f.box(j*1.35,5.68,.078,1.28,1.3,.04,"ocean")
            f.box(j*1.35,6.11,.102,1.27,.05,.035,"arctic")
        f.box(0,4.73,.066,7.2,.13,.079,"rescue")
        f.box(0,4.52,.174,7.5,.12,.385,"gasket")
    # Structure ties both ends of the gallery into the adjacent wings.
    # Brackets stay above the player's head and originate on existing roofs.
    for x in (.79,2.18):
        g.box((x,3.84,4.126),(.246,.51,.68),"rail")
        g.box((x,3.84,3.92),(.435,.67,.098),"turbine")
        g.tube((x,3.71,3.94),(x,5.92,4.47),.106,"slate",8)
    g.box((7.29,7.27,5.47),(.76,1.46,1.35),"rail")
    g.box((7.29,7.27,6.21),(.84,1.52,.15),"snow")
    for z in (4.27,4.52,4.77):
        g.tube((7.39,8.1,z),(7.39,6.28,z),.108,"saffron" if z==4.52 else "zinco",9)
    # Cantilever stays carry the pipes over the service lane from the roof.
    for y in (-12.86,-10.05):
        g.tube((-8.91,y,5.72),(-7.41,y,6.49),.112,"rail",8)
        g.tube((-7.41,y,6.49),(-7.41,y,5.61),.123,"rail",8)
        g.tube((-7.41,y,6.49),(-1.58,y,4.03),.057,"strand",8)
        g.box((-1.58,y,4.021),(.23,.26,.394),"rescue")
    # Both steel galleries have beams, seam strips and under-lighting.
    for x,y,z,w,d in [(4.1,4.9,4.45,7.15,3.45),(-4.42,-11.45,3.68,6.,3.5)]:
        for j in range(6):
            g.box((x+w*(j/5-.5),y,z-.073),(.16,d,.15),"ink")
        for k in (-1,1):
            g.box((x,y+d*.435*k,z-.136),(w,.13,.13),"zinco")
            g.box((x,y+d*.334*k,z-.16),(w*.55,.082,.035),"glacier")
    g.box((-4.42,-11.45,4.195),(6.23,3.74,.16),"snow")
    for j in range(3):
        y=-11.45+(j-1)*.65
        g.tube((-7.42,y,4.56),(-1.42,y,4.56),.275,"zinco" if j!=1 else "rescue",16)
        for x in (-6.9,-4.42,-1.86):
            g.tube((x-.066,y,4.56),(x+.066,y,4.56),.315,"ink",16)


def mast(g,x,y,z,h):
    g.tube((x,y,z),(x,y,z+h),.057,"ink",9,r2=.033)
    for k in range(3):
        a=k*TAU/3
        dx,dy=cos(a),sin(a)
        g.tube((x+.84*dx,y+.84*dy,z),(x,y,z+h*.65),.01,"strand",5)
    for k in range(4):
        g.tube((x-.27,y,z+h*.65+k*.16),(x+.27,y,z+h*.65+k*.16),.019,"turbine",6)
    g.tube((x,y,z+h),(x,y,z+h+.14),.062,"beacon",10)


def freight(stage):
    g=stage.group("Polar shipping cases")
    rng=Random(2231)
    for i,(x,y,w,d,h,z,m) in enumerate(CARGO):
        wood=m=="timber"
        rail="cedar" if wood else "rail"
        for side in range(4):
            f=Facade(g,x,y,w,d,side)
            width=f.width
            b=f.box
            for top in (z+.081,z+h-.086):
                b(0,top,.016,width-.04,.132,.066,rail)
            for k in (-1,1):
                cx=k*(width*.5-.096)
                b(cx,z+h*.5,.012,.145,h-.04,.08,rail)
                for cz in (z+.1,z+h-.109):
                    b(cx,cz,.044,.165,.197,.061,"zinco")
                    b(cx,cz,.078,.076,.076,.013,"gasket")
            if wood:
                count=max(3,round((h-.3)/.234))
                for j in range(count):
                    step=(h-.29)/count
                    b(0,z+.143+step*(j+.5),.006,width-.37,step-.014,.03,
                      rng.choice(["birch","timber","timber","timber","cedar"]))
                for k in (-1,1):
                    b(k*width*.25,z+h*.5,.039,.078,h,.036,"strand")
            else:
                count=max(3,round((width-.27)/.33))
                for j in range(count):
                    b((j+.5-count/2)*(width-.31)/count,z+h*.49,.011,.093,h-.36,.046,m)
                b(0,z+h*.71,.038,width-.31,.054,.037,"zinco")
                b(0,z+h*.54,.048,.49,.19,.035,"ink")
                b(0,z+h*.56,.075,.36,.046,.034,"turbine")
            f.box(width*.244,z+h*.33,.074,.293,.218,.018,"spray")
            for j in range(5):
                b(width*.244-.1+j*.038,z+h*.34,.085,rng.uniform(.009,.024),.103,.007,"gasket")
            b(-width*.279,z+h*.79,.069,.338,.081,.022,"rescue" if m!="rescue" else "red")
        g.box((x,y,z+h+.008),(w-.12,d-.12,.032),rail)
        for k in (-1,1):
            g.box((x+k*w*.25,y,z+h+.034),(.08,d,.046),"strand")
        if i<17 and i%3!=1:
            g.box((x-w*.074,y,z+h+.067),(w*.78,d*.94,.06),"snow",b=.022)

def site_ring(g,x,y,z,r,letter,colour):
    # Interrupted enamel ring sized to the actual interaction trigger.
    for i in range(20):
        a=TAU*i/20
        for j in range(3):
            q=a+(j-1)*.086
            g.box((x+r*cos(q),y+r*sin(q),z+.006),(.114,r*.086,.011),colour,(0,0,q))
        if i%5==0:
            g.box((x+(r-.21)*cos(a),y+(r-.21)*sin(a),z+.007),(.27,.18,.012),"paint",(0,0,a))
    g.box((x,y,z+.007),(2.44,2.44,.013),colour,(0,0,pi/4))
    g.text(letter,(x,y,z+.018),2.49,"snow",yaw=-pi/2,angle=0)


def radar(stage):
    g=stage.group("Radar platform")
    site_ring(g,4.35,20.25,1.44,4.35,"A","cerulean")
    for j in range(8):
        z=.18*(1+j)
        for k in (-1,1):
            x=(-2 if k<0 else 11.5)+k*(7.93-j)*.42
            g.box((x,20.5,z+.005),(.059,7.55,.011),"rail")
            g.box((x+.01*k,20.5,z-.038),(.052,7.54,.075),"rescue")
            for dy in (-3.5,0,3.5):
                g.box((x-.073*k,20.5+dy,z+.005),(.06,.39,.01),"arctic")
        y=14.5-(7.93-j)*.42
        g.box((4.6,y,z+.005),(3.65,.055,.011),"rail")
        g.box((4.6,y-.01,z-.038),(3.65,.052,.075),"rescue")
    for face in range(4):
        f=Facade(g,4.75,20.5,13.5,12,face)
        for u in (-1,1):
            w=2.12 if face%2 else 2.75
            mid=u*(f.width-w)*.5
            f.box(mid,.706,.025,w,1.38,.059,"slate")
            for j in range(4):
                f.box(mid+(j-1.5)*w/4,.7,.059,.093,1.39,.071,"zinco")
            f.box(mid,1.33,.056,w,.116,.042,"rescue")
    for k in (-1,1):
        g.tube((3.5+.395*k,26.735,.12),(3.5+.395*k,26.735,1.56),.041,"rail")
    for i in range(5):
        g.tube((3.1,26.735,.22+i*.295),(3.9,26.735,.22+i*.295),.043,"rescue",9)
    wall=Facade(g,0,30.45,58,.9,0)
    wall.box(4.35,1.39,.03,8.6,1.62,.11,"cerulean")
    wall.label("A     /     RADAR",4.35,1.41,.102,1.23,"snow")
    # Triangular geodesic shell, white windward cells alternate with blue grey.
    x,y=11.6,10.3
    g.tube((x,y,5.36),(x,y,6.55),2.185,"slate",36)
    g.tube((x,y,6.24),(x,y,6.45),2.32,"rescue",36)
    shell=bmesh.new()
    bmesh.ops.create_icosphere(shell,subdivisions=3,radius=2.89)
    rng=Random(906)
    for face in shell.faces:
        verts=[v.co.copy() for v in face.verts]
        c=sum(verts,Vector())/3.
        if c.z < -1.59: continue
        base=(x,y,8.04)
        g.add([tuple(v) for v in verts],[(0,1,2)],"mica",base)
        g.add([tuple((v*.962+c*.038)*1.004) for v in verts],[(0,1,2)],
            rng.choice(["snow","icecap","frost","drift","snow"]),base)
    shell.free()
    g.tube((x,y,10.87),(x,y,11.19),.064,"rail",9)
    g.sphere((x,y,11.21),(.102,.102,.13),"beacon",9,5)
    # Dish pedestal. The pivot and all moving parts belong to fjell_drive.
    x,y=-8.7,27
    g.tube((x,y,4.32),(x,y,4.68),2.2,"rail",24)
    g.tube((x,y,4.6),(x,y,6.8),1.41,"arctic",24,r2=.95)
    for z in (5.33,6.48):
        r=1.41-(z-4.6)*.205+.044
        g.tube((x,y,z),(x,y,z+.164),r,"snow",24)
    g.tube((x,y,6.78),(x,y,7.19),1.17,"turbine",24)
    g.tube((x,y,7.09),(x,y,7.27),1.26,"ink",24)


def terminal(stage):
    g=stage.group("South cable terminal")
    b,t=g.box,g.tube
    site_ring(g,4.4,-19.6,0.,4.42,"B","vermilion")
    b((5,-20.65,6.42),(19.36,13.92,.19),"rail")
    b((5,-20.65,6.586),(19.27,13.84,.23),"snow",b=.097)
    for i in range(8):
        x=-3.55+i*17.1/7
        b((x,-20.65,5.57),(.114,13.58,.21),"ink")
        b((x,-20.65,5.435),(.242,13.58,.066),"zinco")
        if i in (1,3,5,7):
            for j in (-1,1): b((x,-20.65+j*2.92,5.39),(.105,4.75,.048),"warm")
    for x in (-3.55,13.55):
        b((x,-20.65,5.1),(.375,13.4,.56),"saffron")
        b((x,-20.65,4.799),(.51,13.4,.065),"ink")
        for y,k in [(-14.8,-1),(-26.55,1)]:
            b((x,y,.314),(.94,.94,.63),"rail")
            b((x,y,.65),(.97,.97,.101),"zinco")
            b((x,y,2.23),(.899,.899,1.68),"vermilion")
            for sign in (-1,1):
                yaw=-pi/2*sign
                g.text("B",(x-.455*sign,y,2.25),1.03,"snow",yaw=yaw)
                g.text("B",(x,y-.456*sign,2.25),1.03,"snow",yaw=0 if sign==1 else pi)
            for z in (1.,1.17,3.48):
                b((x,y,z),(.88,.88,.075),"ink")
            for s in (-1,1):
                t((x+.25*s,y,3.71),(x+.25*s,y+k*2.1,5.36),.099,"rescue",7)
                t((x+.25*s,y,4.26),(x+.25*s,y+k*1.16,5.35),.056,"rail",7)
    for side in range(4):
        f=Facade(g,5,-20.65,19,13.6,side)
        f.box(0,6,.037,f.width,.61,.091,"vermilion")
        if side!=0: f.label("B    /    SKYLINE    12",0,6,.098,.672,"snow")
        for k in (-1,1):
            for j in range(4):
                f.box(k*(f.width*.5-.44-j*.33),6,.104,.16,.49,.033,"paint",-.44)
    for x in (-2.25,4.9,12.15):
        for y in (-16,-23.5):
            for k in (-1,1):t((x+.655*k,y,5.61),(x+.655*k,y,5.08),.018,"gasket",6)
            b((x,y,5.076),(1.73,.46,.17),"ink")
            b((x,y,4.981),(1.55,.367,.065),"warm")
    # Drive wheels and suspended bogie guide rails lead out above the end wall.
    for x in (2.7,7.5):
        for k in (-1,1):
            b((x+k*.43,-23.,4.7),(.125,8.8,.19),"rail")
        g.torus((x,-24.11,4.56),.72,.113,"turbine",n=24,k=6)
        g.tube((x,-24.11,4.42),(x,-24.11,5.46),.163,"rail",12)
        for j in range(8):
            a=j*pi/4
            t((x,-24.11,4.56),(x+.67*cos(a),-24.11+.67*sin(a),4.56),.048,"rescue",6)
    for k,x in [(-1,-3.55),(1,13.55)]:
        for s in (-1,1):
            centre=x+.455*s
            b((centre,-19.52,4.16),(.095,3.76,1.06),"oxide")
            b((centre,-19.52,3.593),(.132,3.8,.072),"warm")
            for dy in (-1.63,1.63):
                t((centre,-19.52+dy,4.66),(centre,-19.52+dy,5.65),.026,"gasket",6)
            g.text("B    /    12",(centre+s*.06,-19.52,4.16),1.07,"snow",yaw=s*pi/2)
    f=Facade(g,5.1,-27.25,8.2,5.5,2)
    f.box(0,2.018,.204,7.7,1.28,.05,"oxide")
    f.label("B    /    SKYLINE",0,2.02,.238,1.03,"snow")

def cirque(stage):
    """Eroded ridgelines, snow fields and steep bare rock faces outside the wall."""
    rng=Random(127)
    for ring,(r0,scale,steps,sectors) in enumerate([(40,47,13,208),(91,112,12,240)]):
        g=stage.group(["Western escarpment","Glacial divide"][ring])
        grid=[]
        for j in range(sectors):
            angle=TAU*j/sectors
            a=angle+ring*.81
            # Prominent isolated horns above the summits, cut by radial gullies.
            height=(.53+.12*cos(a*4)+.066*sin(a*13)+.055*sin(a*29)+.019*cos(a*61)
                    +.12*abs(sin(a*8))+.14*(1-abs(sin(a*5)))**4)
            height*=scale*(.7 if ring==0 else 1.08)
            gap=.48+.52*abs(cos(a+.16))**.64 if ring==0 else 1
            spur=.10*cos(a*12)+.069*sin(a*27)-.04*cos(a*37)+.011*sin(a*90)
            row=[]
            for i in range(steps+1):
                q=i/steps
                t=angle+.024*q*sin(a*6)+rng.uniform(-.004,.004)
                r=r0+scale*q*(.77+.09*sin(a*4)+spur)+rng.uniform(-.8,.8)
                z=(-11 if ring==0 else -6)+height*gap*(q+.12*sin(q*pi*2+a*5)*sin(q*pi))
                z+=scale*(.042*cos(a*31+q*3)+.017*cos(a*66)+rng.uniform(-.018,.018))
                row.append(Vector((r*cos(t),r*sin(t),z)))
            row.append(Vector((r*1.23*cos(t),r*1.23*sin(t),-8.)))
            grid.append(row)
        for j,row in enumerate(grid):
            adj=grid[(j+1)%sectors]
            for i in range(steps+1):
                pts=[row[i],row[i+1],adj[i+1],adj[i]]
                fs=((0,1,2),(0,2,3)) if rng.random()>.5 else ((0,1,3),(1,2,3))
                for face in fs:
                    u,v,w=[pts[k] for k in face]
                    n=(v-u).cross(w-u).normalized()
                    altitude=i/steps
                    white=n.z+altitude*.36-.16*n.x+rng.uniform(-.09,.075)
                    if white>.87-ring*.12 or (altitude>.89 and white>.44):
                        m="snow" if white>1.08 else "drift" if n.y>-.3 else "frost"
                    elif white>.66:
                        m="mist" if ring else "shale"
                    elif n.z>.19:
                        m="shale" if ring else ("rock" if n.x>.04 else "ridge")
                    else:
                        m="rock" if ring else rng.choice(["ridge","basalt","gneiss"])
                    g.add([u,v,w],[(0,1,2)],m)
    # A continuous snow field fills the gully beneath the bridge and slopes.
    g=stage.group("Gully")
    g.box((0,0,-6.68),(245,245,1.06),"drift")
    g.box((0,0,-4.71),(59.4,61.54,3.26),"ridge")
    # Join the foothills and the outer ridge with a continuous snow basin.
    # A high camera can see into the valleys beyond the near escarpment.
    sectors=192
    bands=[]
    for r,h in [(46,-6.7),(56,-3.),(67,1.5),(78,6.),(88,11.),(101,18.),(116,24.),(136,29.)]:
        ring=[]
        for j in range(sectors):
            a=TAU*j/sectors
            drift=(.93*sin(a*11+r*.124)+1.35*cos(a*7-r*.077)+.53*cos(a*23+r*.25))
            ring.append(Vector((r*cos(a),r*sin(a),h+drift*min(1,(r-46)/13))))
        bands.append(ring)
    for inner,outer in zip(bands,bands[1:]):
        for j in range(sectors):
            k=(j+1)%sectors
            m="frost" if outer[j].z-inner[j].z>5.5 else "icecap"
            g.add([inner[j],outer[j],outer[k],inner[k]],[(0,1,2),(0,2,3)],m)
    for k in (-1,1):
        for j in range(29):
            x=-34+j*2.4
            z=rng.uniform(-4.5,-1.3)
            for cx,cy in [(x,k*32.7),(k*32.,x)]:
                r=rng.uniform(1.6,4.)
                g.sphere((cx,cy,z-1.67),(r,r*.88,r*1.17),"rock",6,4,
                         (rng.uniform(-.7,.7),rng.uniform(-.5,.5),rng.random()*pi))
                g.sphere((cx,cy,z-.54),(r*.88,r*.82,r*.71),"drift",7,4)
    from conifers import belt
    belt(stage.group("Spruce belt"))


def fence(stage):
    g=stage.group("Weather barriers")
    for face in range(4):
        x,y,w,d=[(0,30.45,58,.9),(-29.45,0,.9,60),
                 (0,-30.45,58,.9),(29.45,0,.9,60)][face]
        f=Facade(g,x,y,w,d,face)
        h=3.55 if face%2 else 2.4
        f.box(0,h-.062,.069,f.width,.153,.22,"zinco")
        f.box(0,h+.062,-.41,f.width,.145,1.29,"snow")
        f.box(0,.203,.023,f.width,.34,.062,"gneiss")
        f.box(0,h-.33,.051,f.width,.097,.037,"arctic" if face%2==0 else "rescue")
        for i in range(21):
            u=f.width*(i/20-.5)
            f.box(u,h*.5,.056,.118,h,.151,"rail")
            f.box(u,h-.74,.142,.116,.364,.026,"spray")
            if i%4==1:
                f.box(u,h+.328,-.226,.15,.69,.18,"rail")
                f.box(u,h+.61,-.196,.7,.158,.202,"ink")
                f.box(u,h+.61,-.084,.61,.079,.048,"glacier")
        if face%2:
            for i in range(20):
                f.box(f.width*((i+.5)/20-.5),1.7,.032,2.88,.023,.064,"zinco")
        if face==0:
            for k in (-1,1):
                f.box(k*19,1.38,.122,4.1,1.18,.111,"cerulean")
                f.label("A",k*19,1.35,.194,1.33,"snow")
                arrow(f,k*17.85,1.35,.71,-k,"snow",.19)
    # Concrete foundations continue down the cliff below the playable slab.
    g.box((0,0,-2.09),(59.58,61.6,3.12),"gneiss")
    for x in (-29.81,29.81):
        for j in range(-5,6):
            g.box((x,j*5.63,-2.4),(.46,.63,4.58),"slate")


def lines(stage):
    g=stage.group("Freight markings")
    # Ground-level paint follows the main service lanes.
    for k in (-1,1):
        x=k*24.7
        for j in range(8):
            y=-10.82+3.05*j
            g.box((x,y,.004),(.106,1.94,.007),"paint")
        for d in (-1,1):
            g.box((k*22.19,d*5.04,.005),(5.6,.103,.008),"rescue")
            for j in range(7):
                g.box((k*20.4+k*.38*j,d*5.43,.005),(.156,.57,.008),"rescue",(0,0,.46*k*d))
        for j in range(-4,5):
            g.box((j*2.85, k*6.15,.004),(1.89,.078,.007),"paint")
        for j in range(-4,5):
            g.box((k*24.75,j*.715,.004),(1.42,.293,.007),"paint")
        for d in (-1,1):
            x=k*20.26
            g.text("A" if d==1 else "B",(x,d*9.36,.012),1.94,"paint",angle=0,yaw=k*pi/2)
            for j in (-1,1):
                g.box((x+j*.32,d*10.66,.007),(.875,.14,.012),"rescue",(0,0,-d*j*.71))
    # Painted orientation plates at the centre crossroads.
    for i,side,letter,m in [(12,3,"A","arctic"),(12,1,"A","arctic"),
                            (13,3,"B","vermilion"),(13,1,"B","vermilion"),
                            (1,2,"A","arctic"),(4,2,"B","vermilion")]:
        f=Facade(g,*WINGS[i][:4],side)
        f.box(0,2.08,.18,2.48,1.04,.071,m)
        f.label(letter,-.566,2.08,.226,1.09,"snow")
        if side==2:
            arrow(f,.47,2.08,.78,-1,"snow",.228)
        else:
            arrow(f,.47,2.08,.78,(1 if side==1 else -1)*(1 if letter=="A" else -1),"snow",.228)

def cable(q,k):
    # Top hanger of a reversible twin-line aerial tram. The cabin below
    # hangs vertically while the cable follows its own sag curve.
    return (5.1-q*61.,-32.6-q*13.+k*1.59,10.84+9.6*q-2.67*sin(pi*q))


def tramway(stage):
    g=stage.group("Tramway towers")
    for k in (-1,1):
        for i in range(39):
            for z,r in ((0,.041),(.345,.023)):
                a,b=[Vector(cable(q/39,k))+Vector((0,0,z)) for q in (i,i+1)]
                g.tube(a,b,r,"gasket",6)
    for q in (0.,1.):
        x,y,z=cable(q,0)
        for k in (-1,1):
            g.tube((x,y+k*2.24,-8),(x,y+k*1.15,z-.5),.267,"slate",10)
        for j in range(9):
            h=z-.46-j*2.76
            w=1.15+(z-.5-h)*1.09/(z+7.5)
            g.tube((x,y+w*(-1)**j,h),(x,y-w*(-1)**j,h-2.76),.105,"zinco",7)
        g.box((x,y,z-.425),(1.78,5.38,.44),"rescue")
        for k in (-1,1):
            for j in (-1,0,1):
                g.tube((x+.57*j,y+k*1.59-.13,z-.22),(x+.57*j,y+k*1.59+.13,z-.22),.222,"rail",12)
        mast(g,x,y,z,2.3)
    x,y,_=cable(0,0)
    for k in (-1,1):
        g.tube((x,y+1.16*k,9.91),(x+2.7*k,-28.38,6.55),.197,"rescue",10)
        g.tube((x,y+1.17*k,9.78),(x+2.7*k,-28.14,6.51),.103,"ink",10)
    for j in range(3):
        g.box((5.1,-29.18+j*.75,7.1),(6.4,.46,.31),"zinco")


def cab(k):
    g=Mesh("Cabin_W" if k<0 else "Cabin_E")
    b,t=g.box,g.tube
    m="vermilion" if k<0 else "rescue"
    b((0,0,-.09),(1.13,.29,.25),"ink")
    for i in (-1,1):
        t((i*.42,0,-.16),(i*.19,0,-1.09),.069,"zinco",8)
    b((0,0,-1.176),(2.9,2.04,.176),"rail",b=.07)
    b((0,0,-1.076),(2.84,2.01,.073),"frost",b=.027)
    b((0,0,-2.99),(2.76,1.96,.784),m,b=.145)
    b((0,0,-3.37),(2.64,1.81,.126),"rail",b=.053)
    b((0,0,-1.932),(2.64,1.86,1.44),"mirror",b=.095)
    for s in (-1,1):
        for i in (-1,0,1):
            b((1.28*i,.927*s,-1.916),(.082,.11,1.43),"ink")
        b((0,.965*s,-2.65),(2.55,.027,.116),"snow")
        g.text("F  /  12",(0,s*.993,-3.015),.435,"snow" if k<0 else "gasket",
               yaw=0 if s<0 else pi)
        b((s*1.344,0,-2.707),(.094,1.76,.071),"amber")
    return g.finish()


def reflector():
    g=Mesh("Azimuth")
    # Local paraboloid and truss about a single vertical slewing bearing.
    tilt=Matrix.Rotation(radians(57),3,'X')
    def point(r,a,h=0.):
        return Vector((0,0,2.93))+tilt@Vector((r*cos(a),r*sin(a),.091*r*r+h))
    for k in (-1,1):
        g.tube((.93*k,0,0),(.78*k,.245,2.84),.157,"arctic",10)
        g.tube((.84*k,.94,.12),(.78*k,.245,2.84),.094,"rail",8)
    g.tube((0,0,-.025),(0,0,.257),1.22,"rescue",24)
    g.tube((-1.07,.28,2.83),(1.07,.28,2.83),.39,"slate",16)
    sectors=48
    for j in range(sectors):
        a,b=TAU*j/sectors,TAU*(j+1)/sectors
        for i in range(6):
            r,s=(i+.3)*.45,(i+1.3)*.45
            g.add([point(r,a),point(s,a),point(s,b),point(r,b)],
                  [(0,1,2,3)],"frost" if j%4==0 else "snow")
            g.add([point(r,a,-.058),point(s,a,-.058),point(s,b,-.058),point(r,b,-.058)],
                  [(3,2,1,0)],"zinco")
            if j%4==0:
                g.tube(point(r,a,-.118),point(s,a,-.118),.082,"rail",6)
        g.tube(point(2.835,a,-.03),point(2.835,b,-.03),.074,"vermilion",7)
        if j%16==0:g.tube(point(2.61,a),point(0,0,2.39),.037,"slate",7)
    g.tube(point(0,0,2.18),point(0,0,2.69),.198,"ink",14)
    g.tube(point(0,0,2.39),point(0,0,2.61),.214,"rescue",14)
    return g.finish()


def drive():
    reset()
    palette()
    bpy.context.scene.frame_end=721
    dish=reflector()
    dish.location=(-8.7,27.,7.26)
    actions(dish,{"Current":[(t,(0,0,0),(0,0,yaw)) for t,yaw in
                           [(0,37),(6,-26),(12,14),(18,68),(24,37)]]})
    for k in (-1,1):
        o=cab(k)
        x,y,z=cable(.5,k)
        o.location=(x,y,z)
        o.rotation_euler.z=atan2(13,61)
        frames=[]
        for j in range(49):
            phase=TAU*j/48.
            q=.5+k*.425*cos(phase)
            p=cable(q,k)
            frames.append((j*.5,(p[0]-x,p[1]-y,p[2]-z),
                           (1.16*sin(phase*4),k*1.71*cos(phase),0)))
        actions(o,{"Current":frames})
    save("props/fjell_drive")
    export("models/fjell_drive",True)


def build():
    reset()
    palette()
    stage=Stage("Fjell 12",[29,30],True)
    layout(stage)
    buildings(stage)
    freight(stage)
    radar(stage)
    terminal(stage)
    lines(stage)
    fence(stage)
    cirque(stage)
    tramway(stage)
    stage.finish("fjell")
    drive()
