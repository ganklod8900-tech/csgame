"""Portable service console. Both hands, buttons, indicators and props share one clock."""
from kit import *
import arsenal

DURATION=3.
PALETTE={'Pair':'phosphor','Reset':'amber'}

def animate(obj,keys):
    actions(obj,{label:[(t,(0.,y,0.),(0,0,0)) for t,y in points]
                 for label,points in keys.items()})

def dial(g,x,z,outer):
    # Machined retaining flange, cap, gasket and a painted index.
    for r,y,m in [(.014,-.023,'rubber'),(.011,-.025,'nickel'),(.0095,-.029,outer)]:
        g.tube((x,-.019,z),(x,y,z),r,m,20,bevel=.0007)
    g.box((x,-.02955,z+.002),(.002,.001,.012),'port',b=.00024)
    for i in range(7):
        a=i*pi/6.
        g.box((x+.017*cos(a),-.0208,z+.017*sin(a)),(.0027,.001,.0011),'ceramic',(0,-a,0))

def frame(root,fp):
    g=Mesh('Tide.Link')
    g.box((0,.003,0),(.225,.043,.143),'carbon',b=.009)
    g.box((0,.004,0),(.226,.011,.144),'enamel',b=.004)
    g.box((0,-.013,.003),(.218,.015,.131),'receiver',b=.0055)
    g.box((0,-.021,.008),(.159,.007,.101),'rubber',b=.003)
    g.box((0,-.024,.008),(.15,.003,.094),'display',b=.001)
    # Back panel and large identity marks are readable on the world model.
    g.box((0,.027,0),(.162,.014,.118),'navy',b=.005)
    g.box((.039,.035,.001),(.042,.009,.091),'copper',b=.004)
    for j in range(3):
        g.box((.039,.040,.025-j*.015),(.032,.002,.006),'ceramic',(0,.36,0))
    for j in range(5):
        g.box((-.038,.034,-.031+j*.016),(.063,.006,.006),'port',b=.001)
    for k in [-1,1]:
        # Thumb rest and finger rail. Hinges stay outside the display.
        x=.131*k
        g.tube((x,.014,-.074),(x,.014,.074),.017,'rubber',18,bevel=.003)
        for j in range(8 if fp else 3):
            z=(j/(7 if fp else 2)-.5)*.096
            g.tube((x,.014,z),(x,.014,z+.003),.018,'carbon',14)
        for s in [-1,1]:
            g.box((.119*k,.01,.066*s),(.067,.045,.021),'copper',b=.006)
            g.box((.088*k,0,.066*s),(.018,.054,.022),'rubber',b=.005)
            g.tube((x,-.011,.066*s),(x,-.014,.066*s),.0052,'nickel',12,bevel=.0006)
            g.box((x,-.014,.066*s),(.006,.0011,.0015),'port',(0,.42*k*s,0))
            if fp:
                for j in range(5):
                    g.box((.124*k+j*.005*k,-.009,.055*s),(.002,.005,.005),'safety')
        dial(g,k*.093,-.029,'enamel' if k<0 else 'safety')
        g.tube((.099*k,-.019,.032),(.099*k,-.025,.032),.014,'port',22,bevel=.001)
        g.tube((.099*k,-.024,.032),(.099*k,-.027,.032),.0115,'nickel',22)
        button=Mesh('Acknowledge'+('.L' if k<0 else '.R'))
        button.tube((.099*k,-.026,.032),(.099*k,-.033,.032),.0104,
                    'enamel' if k<0 else 'copper',20,bevel=.001)
        button.box((.099*k,-.033,.032),(.009,.001,.0023),'ceramic')
        keys={}
        for label in PALETTE:
            cue=.433 if (label=='Pair')==(k>0) else .9
            keys[label]=[(0,0),(cue-.1,0),(cue,.003),(cue+.267,.003),(cue+.4,0),
                         (2.3,0),(2.43,.003),(2.66,.003),(2.8,0),(3,0)]
        animate(button.finish(root,pivot=(.099*k,-.029,.032)),keys)
        empty('Socket.'+('Left' if k<0 else 'Right'),(.143*k,-.03,-.019),root)
        for j in range(4):
            g.box((k*(.055+.004*j),-.021,-.052),(.002,.002,.011),
                  'nickel' if k<0 else 'copper',(0,.36,0))
    g.box((0,-.02,-.053),(.086,.005,.013),'port',b=.0015)
    g.box((-.046,0,.073),(.043,.034,.02),'carbon',b=.004)
    g.box((-.046,-.016,.074),(.028,.004,.005),'phosphor',b=.001)
    g.tube((-.067,.003,.07),(-.067,.003,.096),.007,'rubber',16,bevel=.002)
    g.tube((-.067,.003,.096),(-.067,.003,.108),.006,'copper',16,bevel=.0015)
    if fp:
        g.text('T I D E   /   0 7',(0,-.0227,-.053),.013,'ceramic')
        g.text('LINK',(.042,-.0259,.036),.019,'phosphor')
        g.text('RLY   07',(.042,-.0259,.016),.012,'dim')
        for i in range(8):
            h=.004+.015*abs(sin(i*1.24))
            g.box((.02+i*.006,-.0259,-.003),(.003,.0005,h),'dim')
        for s in [-1,1]:
            for j in range(4):
                g.box((s*.092,-.021,.011-.005*j),(.016,.001,.002),'port',b=.00035)
    g.finish(root,uv=4.)

def signal(root,fp):
    g=Mesh('Bearing')
    c=Vector((-.032,-.026,.017))
    for r in [.012,.022,.031]:
        g.torus(c,r,.00054,'dim',(pi/2,0,0),40 if fp else 20,4)
    g.box(c,(.069,.00041,.00064),'dim')
    g.box(c,(.00064,.00041,.069),'dim')
    for x,z in [(.012,.017),(-.009,.006),(-.019,-.012)]:
        g.box(c+Vector((x,-.00043,z)),(.004,.00068,.004),'phosphor',(0,.785,0))
    for i in range(12):
        g.box((-.0605+i*.011,-.02596,-.027),(.009,.00065,.009),'dim')
    g.finish(root)
    sweep=Mesh('Sweep')
    sweep.box(c+Vector((0,-.0012,.0145)),(.0019,.0005,.031),'phosphor')
    sweep.tube(c+Vector((0,-.0016,0)),c+Vector((0,-.002,0)),.0034,'phosphor',12)
    actions(sweep.finish(root,pivot=c),{label:[(i/4,(0,0,0),(0,s*i*45,0)) for i in range(13)]
            for label,s in [('Pair',1),('Reset',-1)]})
    # Two sets of differently coloured bars are occluded by the display
    # until the matching track brings each one forward. No alpha animation.
    for i in range(12):
        for label,color in PALETTE.items():
            b=Mesh(label+'.%02d'%i)
            x=(-.0605+i*.011)*(1 if label=='Pair' else -1)
            b.box((x,-.023,-.027),(.009,.0006,.009),color)
            t=.2+.22*i
            # Explicitly key the inactive row behind the display. In Blender
            # muting one strip leaves its last evaluated pose on the object.
            keys={action:[(0,0),(3,0)] for action in PALETTE}
            keys[label]=[(0,0),(t-.067,0),(t,-.004),(3,-.004)]
            animate(b.finish(root,pivot=(x,-.023,-.027)),keys)

def build(fp):
    reset()
    arsenal.colors()
    mat('display','051c2b',.27,.04)
    mat('phosphor','43efce',.24,.06,0,1.2)
    mat('dim','286279',.38,.14,0,.32)
    mat('amber','ffad43',.26,.06,0,1.12)
    root=empty('Console')
    frame(root,fp)
    signal(root,fp)
    if fp:
        for k in [-1,1]:
            arsenal.hand(root,k,1,handle=(k*.150,-.008,-.009))
    tracks={}
    for label,s in [('Pair',1),('Reset',-1)]:
        tracks[label]=[(0,(.04*s,-.081,-.294),(26,8*s,9*s)),
           (.23,(0,.002,.009),(-2.2,-1.1*s,-1.8*s)),(.42,(0,0,0),(0,0,0)),
           (.73,(-.004*s,.001,-.002),(1.3,1.7*s,1.1*s)),
           (1.18,(0,-.003,.003),(-1.6,-.8*s,-.4*s)),
           (1.9,(.004*s,0,-.002),(.54,.33*s,-.71*s)),
           (2.45,(0,.003,0),(1.,1.2*s,1.4*s)),
           (2.78,(0,.002,.006),(-1.,0,0)),(3,(-.048*s,-.067,-.29),(22,-11*s,-6*s))]
    actions(root,tracks)
    from contact import bake
    for obj in bpy.context.scene.objects:
        if obj.type=='MESH' and obj.name.startswith(('Tide.Link','Arm.')):
            bake(obj)
    name='link' if fp else 'link_world'
    bpy.context.scene.frame_end=91
    save('props/'+name)
    export('models/'+name,anim=True)
