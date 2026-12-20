"""Original tidal foundations, survey piers and launch for Caldera.
The playable footprint, ladders, light volumes and nav data stay in caldera.
Coordinates in metres, Blender Z up. The launch points towards local +Y.
"""
from math import pi, sin, cos
from random import Random

from kit import Mesh, actions, mat
from mathutils import Vector

SEA = -2.45
TAU = 2*pi
LAUNCH = "Sounding_14"


def palette():
    mat('gabbro','424e55',.94,0,1)
    mat('strata','63717a',.95,0,1)
    mat('tuff','7c8988',.86,0,1)
    mat('wash','334443',.49,.06,1)
    mat('sedge','516e45',.91,0,5)
    mat('scrub','879452',.93,0,5)
    mat('quay','888c85',.89,0,3)
    mat('bilge','183343',.35,.39,2)
    mat('pilot','e46026',.42,.23,2)
    mat('marine','e7e4ce',.41,.26,2)
    mat('rope','c1ab7e',.83,0,5)
    mat('tint','124053',.136,.7,0)
    mat('gold','f5ad19',.42,.28,2)
    mat('nav_port','ff3016',.21,.14,0,.67)
    mat('nav_starboard','48e5a3',.21,.14,0,.68)


def outcrop(g,rng,xy,size,h,small=False):
    """Split rock into irregular horizontal lava flows with tilted bedding."""
    count=7 if small else 11
    nori=rng.uniform(.0,TAU)
    sx,sy,sz=cos(nori),sin(nori),rng.uniform(.04,.15)
    radii=[rng.uniform(.81,1.17) for _ in range(count)]
    top=[rng.uniform(-.12,.07) for _ in range(count)]
    tiers=[(-.26,.77),(.04,1.),(.56,.91),(.95,.54)] if small else [
        (-.37,1.),(.03,.99),(.16,.93),(.38,.84),(.401,.79),(.70,.76),(.744,.65),(.94,.56),(1.,.33)]
    rows=[]
    for j,(v,width) in enumerate(tiers):
        ring=[]
        for i in range(count):
            a=TAU*i/count
            factor=width*radii[i]*rng.uniform(.93,1.06)
            x,y=cos(a)*factor*size[0],sin(a)*factor*size[1]
            z=SEA+h*(v+top[i]*max(.0,v)+sz*(sx*cos(a)+sy*sin(a))*max(v,0.))
            ring.append((xy[0]+x+sx*h*.09*v,xy[1]+y+sy*h*.09*v,z))
        rows+=ring
    faces=[]
    materials=[]
    shades=['wash','gabbro','strata','gabbro','strata','gabbro','tuff','strata']
    for j in range(len(tiers)-1):
        for i in range(count):
            a=j*count+i
            b=j*count+(i+1)%count
            faces.extend([(a,b,b+count),(a,b+count,a+count)])
            col=shades[j] if rng.random()<.79 else rng.choice(['gabbro','strata','tuff'])
            materials.extend([col,col])
    faces.append(tuple(range(len(rows)-count,len(rows))))
    materials.append('tuff' if small or h>18 else 'sedge')
    g.add(rows,faces,materials)


def horizon(g):
    rng=Random(7039)
    # A clear reach of open water beyond the wind farm, with coves instead
    # of a ring of cones. Keep the western sunset and east channel unobstructed.
    for angle,width,range_m in [(1.1,.84,154),(1.98,.49,145),(2.62,.58,162),
                                (3.91,.64,158),(4.88,.75,137),(5.44,.62,162),(.31,.48,146)]:
        for j in range(6):
            u=j/5.
            a=angle+(u-.5)*width
            r=range_m+rng.uniform(-7,13)
            h=10+(sin(u*pi)**.68)*rng.uniform(12,26)
            size=rng.uniform(16,28)
            outcrop(g,rng,(cos(a)*r,sin(a)*r),(size,size*.89),h)
            if j%2:
                outcrop(g,rng,(cos(a-.03)*(r-17),sin(a-.03)*(r-17)),(13.,14.),h*.38,True)


def line(g,a,b,sag,radius,material,steps=6):
    a,b=Vector(a),Vector(b)
    p=a
    for i in range(1,steps+1):
        u=i/steps
        q=a.lerp(b,u)-Vector((0,0,4*sag*u*(1-u)))
        g.tube(p,q,radius,material,6)
        p=q


def foundations(g):
    rng=Random(1944)
    b,t=g.box,g.tube
    for side in (-1,1):
        # Retaining walls support the outer palms at z=-1, and the dispatch
        # buildings beyond each spawn stand on concrete cap beams.
        b((side*32.75,0,-2.23),(6.33,69.6,2.38),'quay')
        b((side*33,0,-1.045),(5.99,69.15,.13),'sedge')
        b((side*35.9,0,-1.94),(.68,70,2.08),'quay')
        b((side*36.25,0,-2.37),(.13,70.,.66),'wash')
        b((side*36.06,0,-.85),(.91,70.,.24),'chalk')
        b((0,side*38,-1.64),(68.,8.6,3.23),'quay')
        b((0,side*42.33,-2.38),(68,.15,.49),'wash')
        b((0,side*42.23,-.08),(68,.52,.24),'chalk')
        for i in range(-6,7):
            y=i*5.4
            b((36.22*side,y,-1.86),(.45,.47,2.21),'charcoal')
            b((36.24*side,y,-.86),(.48,.50,.22),'signal')
            b((i*5.38,side*42.37,-1.25),(.64,.56,2.77),'basalt')
            b((i*5.38,side*42.37,.114),(.81,.76,.21),'steel')
            if i%2==0:
                for end in (-1,1):
                    x=i*5.38+end*.18
                    t((x,side*42.37,.2),(x,side*42.37,.68),.124,'charcoal',8)
                    t((x,side*42.37,.64),(x,side*42.37,.72),.17,'signal',8)
        # Small fragments of volcanic shore armour slope down into the lagoon.
        for i in range(33):
            y=i*2.-32.
            if (side<0 and -19<y<3) or (side>0 and 1<y<20):continue
            outcrop(g,rng,(side*rng.uniform(36.2,37.3),y),(rng.uniform(.9,1.62),1.53),
                    rng.uniform(.39,1.19),True)
        for i in range(4):
            x,y=side*(49+i*18),19-i*14
            t((x,y,-4.5),(x,y,-.98),1.67,'gold',12,1.28)
            t((x,y,-2.70),(x,y,-2.06),1.50,'wash',12,1.43)
            t((x,y,-1.01),(x,y,-.79),1.87,'charcoal',12)
            t((x,y,-.8),(x,y,.42),.88,'gold',12)
            if i==0:
                g.torus((x,y,.12),1.71,.044,'gold',n=16,k=4)
                for j in range(8):
                    a=j*TAU/8
                    t((x+1.71*cos(a),y+1.71*sin(a),-.87),(x+1.71*cos(a),y+1.71*sin(a),.12),
                      .048,'galvanized',5)


def jetty(g,side,y,depth):
    b,t=g.box,g.tube
    x=side*38.14
    b((x,y,-1.87),(3.61,depth,.68),'basalt')
    b((x,y,-1.50),(3.8,depth+.1,.21),'charcoal')
    count=int(depth/.39)
    for i in range(count):
        b((x,y+((i+.5)/count-.5)*depth,-1.36),
          (3.61,depth/count-.023,.16),'cedar' if i%3 else 'wood')
    for s in (-1,1):
        b((x+1.72*s,y,-1.25),(.085,depth,.09),'gold')
        for j in range(-2,3):
            dx=x+1.58*s
            dy=y+j*(depth-.55)/4
            t((dx,dy,-3.2),(dx,dy,-.58),.155,'charcoal',9)
            t((dx,dy,-.69),(dx,dy,-.52),.192,'foam',9)
            t((dx,dy,-.91),(dx,dy,-.83),.163,'signal',9)
    for i in range(-2,3):
        dy=y+i*(depth-.9)/4
        g.torus((side*40.02,dy,-1.78),.284,.098,'rubber',(0,pi/2,0),12,5)
        t((side*39.8,dy,-1.21),(side*40.03,dy,-1.53),.033,'rope',5)
    for k in (-1,1):
        b((side*36.79,y+k*(depth*.5-2),-1.033),
          (1.66,2.3,.136),'steel',(0,.25*side,0))
    if side>0:
        for j in (0,1):
            yy=y+3.8*j-2
            b((x,yy,-.49),(2.27,3.25,1.52),'oxide' if j else 'deep',b=.063)
            for v in range(-4,5):
                b((x,yy+.34*v,.305),(2.24,.072,.07),'steel')
            for s in (-1,1):
                b((x+1.08*s,yy,.291),(.11,3.26,.103),'chalk')


def coast(g):
    palette()
    foundations(g)
    jetty(g,-1,-8,16)
    jetty(g,1,10,14)
    horizon(g)



def launch():
    """Coastal survey cutter No.14. One animated mesh with pivot at waterline."""
    palette()
    g=Mesh(LAUNCH)
    b,t=g.box,g.tube

    def stations(width,length,base,sheer=0):
        half=[(.73,-.985),(.91,-.90),(.99,-.62),(1.,.18),
              (.93,.46),(.77,.68),(.51,.85),(.21,.964),(.04,1.)]
        return [(w*width,y*length,base+sheer*max(0.,y)**2)
                for w,y in half+[(-w,y) for w,y in reversed(half)]]

    def belt(lower,upper,name):
        g.rings([lower,upper],name,caps=False)
    keel=stations(1.22,5.51,-.63)
    chine=stations(1.68,5.82,.27,.08)
    stripe=stations(1.757,5.91,.44,.13)
    top=stations(1.83,6.,1.055,.36)
    g.add(keel,[tuple(reversed(range(len(keel))))],'bilge')
    belt(keel,chine,'bilge')
    belt(chine,stripe,'marine')
    belt(stripe,top,'pilot')
    rim=stations(1.846,6.034,1.205,.36)
    belt(top,rim,'rubber')
    deck=stations(1.71,5.91,1.21,.35)
    belt(rim,deck,'rubber')
    # Build the sloping deck as strips to keep the bow triangulation stable.
    g.add(deck,[(i,i+1,16-i,17-i) for i in range(8)],'steel')
    for j in range(3):
        b((0,-5.69+.011*j,1.07+.086*j),(2.43,.19,.059),'rubber')
    b((0,-1.52,1.415),(2.33,1.15,.36),'marine',b=.097)
    b((0,-1.49,1.603),(1.99,.87,.044),'galvanized')
    b((0,-3.62,1.432),(1.49,2.11,.411),'marine',b=.06)
    for j in range(-4,5):
        b((0,-3.62+j*.162,1.651),(.61,.083,.041),'charcoal')
    b((0,-4.93,1.47),(.79,.41,.52),'gold',b=.046)
    for k in (-1,1):
        # Wheelhouse side windows and aluminium sliding door frames.
        x=k*1.31
        b((k*1.52,-2.48,1.46),(.182,4.48,.48),'pilot')
        b((k*1.53,-2.48,1.722),(.2,4.51,.057),'marine')
        b((x*.86,-.213,1.728),(.27,1.23,1.01),'marine',b=.045)
        b((x,1.36,1.875),(.137,4.03,1.285),'marine',b=.052)
        b((k*1.393,1.4,2.045),(.056,4.09,.18),'pilot')
        for i,(y0,y1) in enumerate([(-.56,.45),(.56,1.75),(1.87,2.932)]):
            g.prism([(y0,2.36),(y1,2.36),(y1+.19,3.21),(y0+.03,3.21)],
                    .089,'tint',(x,0,0))
            b((k*1.371,y0,2.739),(.105,.087,1.041),'marine',(-.067,0,0))
        b((k*1.397,3.066,2.773),(.11,.114,1.033),'marine',(-.213,0,0))
        b((k*1.44,1.22,2.28),(.067,4.01,.091),'steel')
        for pos in (.029,.306,.584,.86):
            b((k*1.443,pos-.6,1.72),(.092,.072,.105),'charcoal')
        g.torus((k*1.39,-.116,2.56),.342,.08,'pilot',(0,pi/2,0),18,6)
        for a in range(4):
            d=a*pi*.5
            b((k*1.396,-.116+.34*sin(d),2.56+.34*cos(d)),(.181,.147,.18),'marine',(-d,0,0))
        for y in (-4.91,-3.1,-1.35,1.69,3.2):
            fx=k*(1.84 if -3.2<y<2.1 else 1.62)
            t((fx,y,.39),(fx,y,1.18),.134,'rubber',8)
            t((fx,y,1.13),(fx*.892,y,1.48),.022,'rope',5)
        # Stainless bow rail following the sheer.
        spine=[(k*x,y,z) for x,y,z in [(1.53,2.75,1.37),(1.36,3.76,1.43),
                        (.91,4.83,1.51),(.36,5.62,1.58),(.0,5.84,1.6)]]
        for i,(u,v,w) in enumerate(spine):
            if i!=4 or k==1:t((u,v,w-.08),(u,v,w+.61),.028,'zircon',6)
            if i:
                p,q,r=spine[i-1]
                for d in (.32,.61):
                    t((u,v,w+d),(p,q,r+d),.031,'zircon',6)

    b((0,1.31,1.82),(2.561,4.23,1.12),'marine',b=.06)
    b((0,1.261,2.766),(2.49,3.92,1.),'charcoal')
    b((0,3.344,2.787),(2.599,.087,1.016),'tint',(-.215,0,0))
    for x in (-1.266,-.431,.431,1.266):
        b((x,3.416,2.781),(.078,.137,1.08),'marine',(-.215,0,0))
    for x in (-.866,0,.866):
        t((x,3.38,2.421),(x+.27,3.477,2.877),.021,'polymer',5)
    b((0,-.742,2.795),(2.26,.081,.79),'tint')
    b((0,-.817,2.23),(.895,.074,1.946),'marine')
    b((0,-.86,2.65),(.66,.063,.66),'tint')
    b((0,1.27,3.331),(3.11,4.85,.19),'pilot',b=.069)
    b((0,1.26,3.465),(2.94,4.69,.128),'marine',b=.055)
    for k in (-1,1):
        b((k*1.23,1.317,3.57),(.054,3.82,.092),'galvanized')
        b((k*1.458,2.17,3.552),(.31,.467,.219),'bilge')
        t((k*1.472,2.17,3.651),(k*1.472,2.17,3.82),.097,
          'nav_port' if k<0 else 'nav_starboard',8)
        t((k*.957,-.53,3.49),(k*.957,-.53,4.26),.161,'charcoal',10)
        t((k*.957,-.53,4.217),(k*.957,-.734,4.39),.16,'galvanized',10)
    b((0,2.04,3.576),(1.62,1.42,.088),'tint')
    for x in [-.54,0,.54]:
        b((x,2.04,3.622),(.031,1.42,.019),'zircon')
    for y in (1.69,2.04,2.39):
        b((0,y,3.622),(1.62,.03,.019),'zircon')
    t((0,0,3.49),(0,0,5.21),.119,'galvanized',10,.063)
    t((-.92,0,4.37),(.92,0,4.37),.058,'steel',6)
    t((0,0,5.18),(0,0,5.31),.128,'gold',9)
    t((0,0,5.31),(0,0,5.47),.098,'light',9)
    for k in (-1,1):
        t((.84*k,0,4.35),(.84*k,0,5.92),.022,'vent',5,.011)
    t((0,.68,3.5),(0,.68,3.83),.17,'steel',8)
    t((0,.68,3.82),(0,.68,4.06),.48,'marine',12,.42)
    b((0,.68,4.067),(1.02,.246,.152),'pilot',b=.022)
    b((0,4.16,1.52),(.8,.973,.113),'marine',b=.043)
    b((0,4.16,1.593),(.677,.848,.041),'tint')
    t((0,5.238,1.44),(0,5.238,1.824),.174,'charcoal',8)
    t((0,5.238,1.823),(0,5.238,1.881),.195,'steel',8)
    g.text('14',(0,3.458,1.997),.97,'bilge',yaw=pi)
    g.text('TIDE    14',(0,-5.947,.794),.41,'marine')
    part=g.finish(uv=.52)
    part.location=(-42.34,-8,SEA)
    # 6 seconds matches the wind farm cycle. The first and final keys agree.
    samples=[]
    for frame in range(0,181,5):
        t0=TAU*frame/180
        samples.append((frame/30,(.032*sin(t0*2),0,.064*sin(t0*2)+.018*sin(t0*5)),
                        (.56*sin(t0*2),1.42*sin(t0*3),.18*sin(t0))))
    actions(part,{'Current':samples})
    # Exact velocities at both sides of the loop, including the end keys.
    for fc in part.animation_data.nla_tracks[0].strips[0].action.fcurves:
        for point in fc.keyframe_points:point.interpolation='LINEAR'
    return part

