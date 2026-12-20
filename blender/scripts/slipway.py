"""Slipway 08. Service pier, five powered tracks and two folding practice plates."""
from kit import *
from caldera import colors, point, size
import harbour

DECK = 3.2
LANES = [(-6.45, 1.8), (-3.45, 4.7), (0., 7.6), (3.45, 4.7), (6.45, 1.8)]

def materials():
    colors()
    harbour.palette()
    mat('slate', '254353', .77, .16, 2)
    mat('blueprint', '236379', .56, .23, 2)
    mat('inset', '152836', .61, .48, 2)
    mat('stripe', 'fbb839', .41, .21, 2)
    mat('bone', 'efe8d1', .57, .23, 2)
    mat('relay', '23c6b4', .32, .19, 2)
    mat('lit', '7fffe4', .25, .1, 0, 1.7)
    mat('stop', 'fa5425', .45, .17, 2)
    mat('fire', 'ff7831', .32, .09, 0, 1.6)

def plate(hold):
    reset()
    materials()
    color, diode = ('relay', 'lit') if hold else ('stop', 'fire')
    g = Mesh('Slider')
    g.box((0,0,.048),(.76,.42,.132),'inset',b=.021)
    g.box((0,.054,.115),(.48,.28,.096),'steel',b=.017)
    g.tube((-.33,0,.164),(.33,0,.164),.094,'charcoal',16,bevel=.01)
    for k in (-1,1):
        g.box((k*.263,0,.132),(.105,.23,.184),'bone',b=.026)
        g.tube((k*.315,0,.164),(k*.341,0,.164),.071,'steel',12,bevel=.009)
        g.tube((k*.341,0,.164),(k*.349,0,.164),.04,'inset',6,smooth=False)
        for y in (-.14,.14):
            g.tube((k*.341,y,.012),(k*.372,y,.012),.064,'vent',12)
        g.box((k*.28,-.213,.05),(.135,.01,.026),'indicator')
    g.finish(uv=2)
    g = Mesh('Stencil')
    for k in (-1,1):
        g.box((k*.137,0,.487),(.101,.114,.636),'steel',b=.013)
        g.box((k*.137,-.06,.479),(.076,.016,.414),color)
        g.box((k*.137,-.072,.383),(.077,.01,.049),'foam')
    g.box((0,0,.99),(.566,.16,.826),'inset',b=.048)
    g.box((0,-.086,1.012),(.51,.038,.737),color,b=.017)
    g.box((0,.093,1.001),(.382,.044,.552),'steel',b=.02)
    for k in (-1,1):
        g.box((k*.258,-.084,1.186),(.038,.027,.291),diode,b=.008)
        for z in [.722,1.296]:
            g.tube((k*.209,-.103,z),(k*.209,-.115,z),.017,'charcoal',8)
    g.box((0,0,1.422),(.175,.093,.17),'steel')
    g.box((0,0,1.593),(.34,.216,.321),'charcoal',b=.052)
    g.box((0,-.107,1.604),(.31,.023,.236),color,b=.011)
    g.box((0,-.122,1.609),(.28,.018,.106),'inset')
    g.box((0,-.135,1.614),(.151,.011,.044),diode)
    # Readable without distinguishing orange from turquoise.
    if hold:
        g.prism([(-.193,.172),(-.193,-.043),(0,-.227),(.193,-.043),(.193,.172)],
                .026,'inset',(0,-.12,1.091),(0,0,-pi/2))
        for a in (0,pi/2):
            g.box((0,-.14,1.095),(.231,.017,.067),'foam',(0,a,0))
    else:
        for r,y,m in [(.196,-.123,'bone'),(.151,-.134,'inset'),(.093,-.143,diode),(.042,-.154,'inset')]:
            g.tube((0,y+.012,1.093),(0,y,1.093),r,m,28)
    g.box((0,-.11,.769),(.206,.019,.039),'charcoal')
    for i in range(4):
        g.box(((i-1.5)*.045,-.123,.77),(.026,.007,.012),diode)
    moving = g.finish(pivot=(0,0,.164),uv=1.8)
    actions(moving, {'Stand': [(0,(0,0,0),(-90,0,0)),(4/30,(0,0,0),(2,0,0)),
                               (6/30,(0,0,0),(0,0,0))]})
    bpy.context.scene.frame_end = 7
    name = 'slipway_guard' if hold else 'slipway_mark'
    save('props/'+name)
    export('models/'+name, True)

def rail(g,x,y,i):
    z=DECK
    g.box((x,y,z-.022),(3.05,1.07,.102),'charcoal',b=.026)
    g.box((x,y,z+.025),(2.93,.8,.037),'inset')
    for s in [-1,1]:
        g.tube((x-1.422,y+s*.147,z+.063),(x+1.422,y+s*.147,z+.063),.041,'steel',10)
        g.box((x,y+s*.356,z+.05),(2.91,.075,.016),'stripe')
        g.box((x+s*1.428,y,z+.13),(.152,.64,.24),'bone',b=.04)
        g.box((x+s*1.428,y-.24,z+.174),(.108,.174,.081),'charcoal',b=.015)
        g.box((x+s*1.428,y-.332,z+.177),(.066,.011,.032),'indicator')
    for j in range(-8,9):
        g.box((x+j*.145,y-.591,z+.022),(.026,.151 if j%4==0 else .075,.01),'bone')
    g.box((x,y-.986,z+.021),(.98,.46,.008),'slate')
    g.text('0'+str(i+1),(x,y-.992,z+.028),.47,'foam',angle=0)
    for k in [-1,1]:
        for j in range(3):
            g.box((x+k*(.62+j*.17),y-.986,z+.021),(.088,.415,.008),
                  'stripe',(0,0,k*.42))
    for yy in [y-.15,y+.15]:
        g.box((x,yy,z-.9),(3.2,.1,.2),'steel')
    for k in [-1,1]:
        g.box((x+k*1.25,y,z-.424),(.16,.38,.81),'vent')

def gantry(g,solid,lamps):
    z=DECK
    # Side frames, winches, service galleries and staggered standing baffles.
    for s in (-1,1):
        x=s*9.02
        for y in (-8,-2.,4.,10.):
            solid((x,y,z+3.4),(.54,.65,6.8),'oxide','Metal')
            g.box((x,y,z+.48),(.73,.85,.976),'slate',b=.04)
            for j in (1.14,1.44):
                g.box((x,y,z+j),(.56,.67,.16),'bone')
            for a in [-1,1]:
                g.box((x,y+a*.32,z+3.88),(.74,.11,5.76),'pilot')
            g.tube((x,y,z+3.7),(x-s*1.76,y,z+6.55),.142,'oxide',6,smooth=False)
            g.box((x-s*.316,y,z+2.06),(.097,.454,.84),'inset',b=.025)
            for j in range(6):
                g.box((x-s*.371,y,z+1.83+.106*j),(.018,.38,.038),'steel')
            for i in [-1,1]:
                g.tube((x+i*.23,y-.367,z+6.331),(x+i*.23,y-.406,z+6.331),
                       .056,'charcoal',6,smooth=False)
            g.box((x-s*.56,y,z+6.86),(1.81,.78,.26),'steel')
            # Frosted strip light on the inside face.
            g.box((x-s*.433,y,z+2.95),(.386,.463,.298),'inset',b=.045)
            g.box((x-s*.636,y,z+2.95),(.034,.38,.181),'light')
            if y!=-8:
                lamps.append(dict(center=point(x-s*1.29,y,z+2.65),color=[1.8,1.32,.95],radius=4.8))
        g.box((x,-.06,z+6.75),(.84,23.12,.68),'pilot',b=.02)
        g.box((x,1,z+7.186),(1.65,19.8,.24),'charcoal')
        g.box((x,1,z+7.325),(1.76,19.84,.064),'stripe')
        for j in (-1,1):
            for h in (.56,1.08):
                g.tube((x+j*.77,-8.93,z+7.28+h),(x+j*.77,10.88,z+7.28+h),.031,'gold',7)
            for i in range(11):
                yc=-8.91+i*1.975
                g.tube((x+j*.77,yc,z+7.32),(x+j*.77,yc,z+8.37),.031,'gold',7)
        for n in range(3):
            y=-5.+6*n
            solid((x,y,z+.44),(.25,5.39,.88),'blueprint','Metal')
            for j in (1.,1.35):
                g.tube((x,y-2.75,z+j),(x,y+2.75,z+j),.038,'steel',10)
            for j in range(8):
                g.box((x-s*.137,y-2.36+j*.675,z+.474),(.09,.029,.76),'slate')
            g.tube((x,y-2.66,z+1.62),(x,y+2.66,z+6.37),.073,'slate',7)
            for r in range(2):
                harbour.line(g,(x-s*.25,y-2.97,z+6.7),(x-s*.25,y+2.97,z+6.7),
                             .48+r*.24,.025,'charcoal')
        # Overhead line for the large lane sign.
        harbour.line(g,(x,10.,z+6.51),(0,10.,z+5.98),.2,.026,'inset')
    for y in (-8,-2.,4.,10.):
        g.box((0,y,z+6.65),(18.02,.34,.37),'oxide')
        for k in [-1,1]:
            g.box((0,y,z+6.65+k*.21),(18.3,.61,.095),'pilot')
            g.box((k*5.37,y,z+6.323),(3.29,.351,.19),'inset')
            g.box((k*5.37,y,z+6.226),(2.871,.255,.032),'light')
        for i in range(9):
            g.box(((i-4)*2.03,y-.017,z+6.65),(.055,.374,.376),'rust')
    # Crane trolley and double cable drum.
    for s in (-1,1):
        g.box((s*3.75,10.,z+6.1),(1.58,.96,.64),'slate',b=.078)
        for k in [-1,1]:
            x=s*3.75+k*.446
            g.tube((x,9.51,z+6.123),(x,9.366,z+6.123),.204,'steel',20)
            g.tube((x,9.366,z+6.123),(x,9.327,z+6.123),.108,'vent',16)
            g.tube((x,9.58,z+5.92),(x,9.58,z+4.77),.023,'charcoal',7)
    g.box((0,9.58,z+4.343),(10.26,.28,1.47),'inset',b=.067)
    g.box((0,9.43,z+4.343),(10.02,.034,1.28),'slate')
    g.box((0,9.402,z+3.804),(9.87,.022,.042),'stripe')
    g.text('S L I P W A Y',(0,9.392,z+4.412),1.29,'foam')
    for s in [-1,1]:
        g.box((s*4.199,9.397,z+4.397),(1.42,.035,.921),'pilot')
        g.text('08',(s*4.199,9.367,z+4.408),1.12,'bone')
        for i in range(3):
            g.box((s*(2.69+i*.22),9.38,z+4.388),(.104,.023,.61),'stripe',(0,.39,0))
    for x in (-7.98,-5.32,-2.66,0,2.66,5.32,7.98):
        solid((x,10.53,z+1.27),(2.634,.335,2.54),'blueprint','Metal')
        for k in [-1,1]:
            g.box((x+k*1.275,10.319,z+1.29),(.105,.14,2.591),'slate')
        for j in range(10):
            g.box((x-1.078+j*.24,10.345,z+1.39),(.044,.065,2.14),'deep')
        g.box((x,10.266,z+.262),(2.561,.182,.492),'slate')
        g.box((x,10.332,z+2.542),(2.642,.317,.096),'marine')
        g.box((x,10.232,z+2.069),(2.399,.14,.096),'cyan')
    for i,(x,y) in enumerate(LANES):
        # Hang each numeral along the projection of its track.
        k=1.013
        g.box((x*k,y+.24,z+3.024),(.983,.124,.648),'slate',b=.036)
        g.text('0'+str(i+1),(x*k,y+.163,z+3.031),.67,'foam')
        g.box((x*k,y+.163,z+2.764),(.899,.024,.033),'indicator')
        for dx in (-.327,.327):
            g.tube((x*k+dx,y+.293,z+3.254),(x*k+dx,y+.293,z+6.713),.014,'steel',6)
        g.box((x*k,y+.293,z+6.68),(1.41,.265,.193),'charcoal')
        g.box((x*k,y+.3,z+6.75),(.26,5.03,.156),'slate')

def deck(g,solid):
    z=DECK
    solid((0,-1,z-.222),(19.64,24.56,.444),'slate','Metal')
    for k in [-1,1]:
        g.box((k*9.663,-1,z-.562),(.36,24.5,.378),'pilot')
        for x in (2.157,5.133,8.21):
            for j in range(18):
                g.box((k*x,-9.08+j*1.064,z+.022),(.061,.484,.015),'foam')
        for j in range(5):
            y=-11.62+j*5.52
            x=k*7.75
            g.tube((x,y,-3.),(x,y,z-.37),.613,'concrete',20)
            g.tube((x,y,-3.),(x,y,-.756),.629,'wash',20)
            g.tube((x,y,z-1.04),(x,y,z-.39),.745,'basalt',20)
            if j<4:
                g.tube((x,y,z-1.34),(x,y+5.52,-1.2),.168,'steel',8)
        g.tube((k*9.8,-6.4,z-.632),(k*9.8,10.94,z-.632),.112,'steel',10)
        # Stanchions and safety guard around the command deck.
        for j in range(4):
            y=-11.92+j*1.386
            g.box((k*2.906,y,z+.566),(.077,.077,1.148),'charcoal')
        for h in (.565,1.117):
            g.tube((k*2.906,-11.92,z+h),(k*2.906,-7.762,z+h),.048,'gold',12)
        for a in [-1,1]:
            g.box((k*2.05+a*.148,-7.725,z+.582),(.1,.452,1.164),'blueprint',b=.027)
        g.box((k*2.05,-7.724,z+1.147),(.72,.68,.197),'inset',b=.035)
        g.box((k*2.05,-7.724,z+1.248),(.551,.501,.032),'tint')
        for h in range(4):
            g.box((k*2.05,-7.87+h*.102,z+1.274),(.445-h*.066,.03,.015),'lit')
    for i in range(12):
        y=-12.222+i*2.03
        for j in range(10):
            x=(j-4.5)*1.94
            g.box((x,y,z+.006),(1.922,2.014,.02),'quay' if (i+j)%4==2 else 'concrete')
        for k in [-1,1]:
            x=8.062*k
            g.box((x,y,z+.021),(.543,2.021,.02),'inset')
            for n in range(13):
                g.box((x,y-.932+n*.155,z+.036),(.476,.077,.013),'steel')
            g.box((k*7.619,y,z+.018),(.094,2.025,.019),'stripe')
    g.box((0,-7.49,z+.022),(5.21,.226,.006),'stripe')
    g.text('D E C K    0 8',(0,-7.075,z+.031),.628,'charcoal',angle=0)
    for i,(x,y) in enumerate(LANES):rail(g,x,y,i)
    g.box((0,0,harbour.SEA-.12),(418,418,.23),'water')
    harbour.horizon(g)
    for k in (-1,1):
        for j in range(4):
            x=k*(17+j*12)
            y=32+2*j*j+7*(k<0)
            g.tube((x,y,harbour.SEA-.3),(x,y,1.35),.83,'oxide',14)
            g.tube((x,y,1.35),(x,y,11.62),.482,'bone',16,.232)
            g.box((x,y,11.72),(.691,1.648,.736),'marine',b=.134)
            g.tube((x,y-.87,11.72),(x,y-1.13,11.72),.37,'pilot',16)
            for i in range(3):
                r=i*2*pi/3.+j*1.7
                def loc(t):return (x+t*sin(r),y-1,11.72+t*cos(r))
                g.tube(loc(.336),loc(6.04),.206,'bone',6,.087)
                g.tube(loc(6.04),loc(6.83),.088,'pilot',6,.022)

def build():
    reset()
    materials()
    g=Mesh('Slipway')
    world=dict(name='Slipway 08',bounds=[10,14],spawns=[dict(center=point(0,-10,DECK+.015),side=0,yaw=0)],
               solids=[],lights=[],sites=[],cover=[],targets=[],props=[],ladders=[])
    scene=bpy.context.scene
    scene['tide_label']=world['name']
    scene['tide_bounds']=world['bounds']
    scene['tide_practice']=True
    collision=bpy.data.collections.new('Collision')
    scene.collection.children.link(collision)
    def solid(c,d,m,s):
        order=len(world['solids'])
        world['solids'].append(dict(center=point(*c),size=size(*d),surface=s))
        cube=Mesh('COL_%03d'%order)
        cube.box(c,d,'oxide')
        o=cube.finish(pivot=c)
        o.hide_render=True
        o.display_type='WIRE'
        o.hide_set(True)
        o['tide_role']='collision'
        o['tide_order']=order
        o['tide_surface']=s
        collision.objects.link(o)
        bpy.context.collection.objects.unlink(o)
        g.box(c,d,m)
    deck(g,solid)
    gantry(g,solid,world['lights'])
    g.finish(uv=.426)
    world['targets']=[point(x,y,DECK+.08) for x,y in LANES]
    for kind in ('spawns','targets','lights'):
        for i,item in enumerate(world[kind]):
            p=item['center'] if isinstance(item,dict) else item
            marker=empty(kind+'_'+str(i),(p[0],-p[2],p[1]))
            marker.hide_render=True
            marker['tide_order']=i
            marker['tide_role']=kind
            marker.empty_display_type='CUBE' if kind=='targets' else 'SPHERE'
            marker.empty_display_size=.24
            if isinstance(item,dict):
                for key,value in item.items():
                    if key!='center':marker[key]=value
    save('maps/slipway')
    export('maps/slipway')
    Path(output('assets/maps/slipway.json')).write_text(json.dumps(world,indent=1))
    print('SLIPWAY',len(world['solids']),'solids',sum(len(f)-2 for f in g.faces),'triangles')
    for hold in (False,True):plate(hold)
