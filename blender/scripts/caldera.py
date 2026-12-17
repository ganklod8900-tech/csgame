"""Caldera 07 • seawater research station, western breakwater."""
from kit import *

def colors():
    mat('chalk','dfd8c4',.85,0,1);mat('pearl','f2e9d1',.68,0,1)
    mat('concrete','aaada9',.84,0,1);mat('charcoal','2a3e49',.58,.38,2)
    mat('paving','c5bba6',.83,0,3);mat('basalt','525c62',.87,0,3)
    mat('foam','fff8e2',.61,0,2);mat('oxide','d4562e',.72,.12,2)
    mat('rust','944127',.76,.08,2);mat('sea','167986',.52,.34,2)
    mat('deep','185266',.68,.08,1);mat('cyan','39b0b6',.42,.2,2)
    mat('steel','809198',.41,.76,2);mat('vent','152532',.6,.3,2)
    mat('window','407489',.13,.7,0)
    mat('glass','91dbef',.16,.4,0,0,.38)
    mat('signal','ffad24',.58,.16,2)
    mat('wood','b78a57',.74,0,4)
    mat('light','fff9ce',.38,.05,0,3)
    mat('indicator','69ffe0',.3,0,0,2)
    mat('green','3b6850',.9,0,5);mat('leaf','709956',.8,0,5)
    mat('water','22889b',.2,.44,6);mat('distance','849ca1',.9,0,1)
def point(x,y,z):return [round(x,4),round(z,4),round(-y,4)]
def size(x,y,z):return [round(x,4),round(z,4),round(y,4)]

def build(detailed):
    reset();colors()
    world={'name':'Caldera 07','bounds':[30,33],'solids':[],'spawns':[],'sites':[],'targets':[],'lights':[],'ladders':[],'cover':[],'props':[]}
    mesh=Mesh('Caldera' if detailed else 'Blockout')
    box=mesh.box
    collisions=bpy.data.collections.new('Collision')
    bpy.context.scene.collection.children.link(collisions)
    def solid(c,d,m='chalk',surface='Stone',b=0):
        world['solids'].append(dict(center=point(*c),size=size(*d),surface=surface))
        order=len(world['solids'])-1
        collision=Mesh(f'COL_{order:03d}')
        collision.box(c,d,'oxide')
        col=collision.finish(pivot=c)
        col.hide_render=True;col.display_type='WIRE';col.hide_set(True)
        col['tide_role']='collision';col['tide_order']=order;col['tide_surface']=surface
        collisions.objects.link(col)
        bpy.context.collection.objects.unlink(col)
        box(c,d,m if detailed else ('concrete' if c[2]<=0. else m),b=b if detailed else 0)
    def wall(x,y,w,d,h,m='chalk',base=0):
        solid((x,y,base+h/2),(w,d,h),m)
    def lamp(x,y,z,radius,col):
        world['lights'].append(dict(center=point(x,y,z),color=col,radius=radius))
    # North and south deployment, plant volumes and target range.
    for side in range(2):
        k=1 if side else -1
        for i,x in enumerate([0,-2,2,-4,4]):
            y=(28+abs(x)*.52)*k
            world['spawns'].append(dict(center=point(x,y,.015),side=side,yaw=3.14159 if side else 0))
    for x,y,z in [(-22,5,1.26),(22,5,0)]:
        world['sites'].append(dict(center=point(x,y,z),radius=4.6))
    for x,y in [(0,-16),(-4,-19),(3.65,-13),(-15,-26),(17,-26),(-22,-9),(22,0),(2,6),(-11,3)]:
        world['targets'].append(point(x,y,0))
    solid((0,0,-.35),(61,67,.7),'paving')
    for k in [-1,1]:
        wall(0,k*33.5,62,1,4.7,'concrete')
        wall(30.5*k,0,1,66,1.24,'concrete')
        for yy in [-24,19]:
            wall(k*29,yy,2,11,5.4,'deep' if k<0 else 'oxide')
        for side in [-1,1]:
            x=k*12
            y=side*15
            h=7.2+1.65*(k==side)
            col='deep' if k<0 else 'oxide'
            wall(x,y,11,14,h,'chalk')
            if detailed:building(mesh,x,y,k,side,h,col,lamp)
        # Covered passage framing each flank.
        wall(k*24,-12,12,3,.52,'chalk',3.7)
        for x in [18.9,27.1]:
            wall(k*x,-12,1.8,3,3.7,'deep' if k<0 else 'rust')
        lamp(k*23,-12,3.25,5,[1.0,.81,.48])
        wall(12*k,0,2,7,2.9,'deep' if k<0 else 'rust')
        wall(15*k,-2.7,4,1.6,1.6,'concrete')
        wall(9*k,2.7,4,1.6,1.25,'concrete')
        wall(k*20,26,3,7,4.3,'chalk')
    # Elevated western plant and two sets of stairs.
    wall(-23.8,5,12.4,10,1.26,'concrete')
    for k in [-1,1]:
        for i in range(7):
            y=5+k*(5+(6.5-i)*.38)
            wall(-23.8,y,8.4,.38,.18*(i+1),'concrete')
            if detailed:box((-23.8,y+k*.15,.18*(i+1)+.005),(8.4,.06,.01),'signal')
    world['ladders'].append(dict(center=point(-17.35,5,0),height=1.26))
    # Shield breaks the long sightline through middle.
    wall(1.75,-6,6.7,1.8,3.1,'sea')
    wall(-1.75,8,6.7,1.8,3.1,'oxide')
    wall(-4.8,-10,3.4,1.4,1.15,'concrete')
    wall(4.8,11.5,3.4,1.4,1.15,'concrete')
    # Raised observation link with crawl-free passage below.
    wall(0,17,13.05,4,2.7,'deep',4.0)
    lamp(0,17,3.7,6,[.62,.86,1.])
    # Service containers and military transit cases.
    for i,(x,y,w,d,h) in enumerate([(-3,-23,2.25,1.7,1.25),(5.1,-17,2.5,3.6,1.7),(-5.3,-3.3,2,2,2.25),(3,1.7,3,2.1,1.3),(-2,14,3.3,2,1.55),(4,23,3.5,1.8,1.4),(-8,-29,3.3,2.5,1.8),(10,-26,3.4,2.1,1.3),(-10,26,3.4,2,1.5),(14,28,4.1,2,2.1),(-22,-22,2.5,4.5,1.3),(23,-20,3.5,2,1.4),(-25,-5,2.4,4,2.2),(20,-4,3.9,2,2.6),(26,-1,2,2,1.25),(-21,5,2.8,2.4,1.28),(-26,7,2.5,3,2.5),(22,6,3,2.4,1.4),(26,4,2.4,3.2,2.46),(23,16,3.5,2,1.35),(-24,18,2.6,4,2.5),(-13,5.6,2.8,1.5,1.3),(14,5,2.5,2,1.3)]):
        z=1.26 if x<-18 and 0<y<10 else 0
        m=['wood','sea','charcoal','signal','wood','foam'][i%6]
        solid((x,y,z+h/2),(w,d,h),m,'Wood' if m=='wood' else 'Metal',.055)
        for k in [-1,1]:
            world['cover'].append(point(x,y+k*(d*.5+.72),z))
        if detailed:case(mesh,x,y,z,w,d,h,m)
    for x,y in [(-6,-22.7),(6,-9),(6,22.7),(-6,8.7),(-23,-13.85),(23,-13.85)]:
        world['props'].append(point(x,y,0))
    # Visible naming and separate, non-rendering collision/semantic layers.
    if detailed:decorate(mesh,world,lamp)
    mesh.finish(uv=.32)
    scene=bpy.context.scene
    scene['tide_label']=world['name']
    scene['tide_bounds']=world['bounds']
    for key in ['spawns','sites','ladders','lights','targets','cover','props']:
        for i,item in enumerate(world[key]):
            p=item['center'] if type(item)==dict else item
            marker=empty(key+'_'+str(i),(p[0],-p[2],p[1]))
            marker['tide_role']=key;marker['tide_order']=i
            if key=='spawns':
                marker.rotation_euler.z=-item['yaw']
                marker.empty_display_type='SINGLE_ARROW'
            marker.hide_render=True
            if key=='sites':
                marker.empty_display_type='CIRCLE';marker.empty_display_size=item['radius']
            elif key!='spawns':
                marker.empty_display_type='SPHERE';marker.empty_display_size=.24
            if type(item)==dict:
                for k,v in item.items():
                    if k!='center':marker[k]=v
    name='caldera' if detailed else 'greybox'
    nav=root/'assets/maps'/(name+'.nav')
    if nav.is_file():
        import sys
        sys.path.insert(0,str(root/'tools/blender_addon'))
        from tide_bridge import import_navigation
        print('Imported navigation cells',import_navigation(scene,nav))
    save('maps/'+name)
    export('maps/'+name)
    Path(output('assets/maps/'+name+'.json')).write_text(json.dumps(world,indent=1))
    print('solids',len(world['solids']),'triangles',sum(len(f)-2 for f in mesh.faces))

def building(g,x,y,k,side,h,col,lamp):
    # Buildings face into mid. Local sign normals on X facades point toward -k.
    b,t=g.box,g.tube
    xf=x-5.5*k; yaw=-k*pi/2
    b((x,y,h+.19),(11.62,14.61,.38),'pearl',b=.07)
    b((x,y,h+.54),(10.9,13.98,.34),col)
    b((x,y,.29),(11.08,14.08,.58),'concrete')
    b((x,y,.58),(11.11,14.11,.055),col)
    b((x,y,3.94),(11.4,14.32,.23),'charcoal')
    b((x,y,4.08),(11.58,14.44,.09),'foam')
    # Deep window recess with clerestory, frames, blinds and backlit glass.
    for s in [-1,1]:
        xx=x+5.53*s
        b((xx,y,5.41),(.09,13.85,2.1),'vent')
        for i in range(9):
            yy=y+(i-4)*1.51
            b((xx+.059*s,yy,5.39),(.055,1.44,1.87),'window')
            b((xx+.097*s,yy,5.96),(.02,1.45,.05),'charcoal')
            b((xx+.102*s,yy+.732,5.43),(.15,.052,2.05),'steel')
            if i%3==0:b((xx+.116*s,yy,5.81),(.03,1.3,.035),'light')
        for dz in [4.36,6.53]: b((xx+.10*s,y,dz),(.41,14.22,.12),'pearl')
        for end in [-1,1]:
            b((xx+.04*s,y+6.86*end,2.1),(.19,.23,4.),col,b=.03)
    for end in [-1,1]:
        yy=y+7*end
        b((x,yy+.04*end,5.45),(11,.12,2.6),col)
        b((x,yy+.09*end,2.14),(4.1,.19,3.7),'charcoal',b=.06)
        b((x,yy+.195*end,1.7),(3.75,.07,3.4),'steel')
        for i in range(14):b((x,yy+.24*end,.13+.24*i),(3.76,.04,.042),'charcoal')
        b((x,yy+.26*end,3.69),(4.9,.9,.14),'pearl')
        b((x,yy+.39*end,3.607),(2.1,.11,.045),'light')
        lamp(x,yy+.69*end,3.43,3.8,[.93,.85,.62])
        theta=0 if end<0 else pi
        g.text('A   /   INTAKE' if k<0 else 'B   /   RELAY',(x,yy+.108*end,5.53),1.22,'foam',theta)
        for s in [-1,1]:
            b((x+4.47*s,yy+.057*end,1.77),(.065,.09,2.3),col)
            t((x+3.1*s,yy+.165*end,.24),(x+3.1*s,yy+.165*end,3.99),.135,'steel')
            for z in [.5,2.7,3.4]:t((x+3.1*s,yy+.165*end,z),(x+3.1*s,yy+.165*end,z+.09),.16,'charcoal')
        # Alternating charcoal slash stripes on the loading bay.
        for i in range(6):
            b((x+(i-2.5)*.48,yy+.27*end,.51),(.2,.02,.7),'signal',(0,-.5,0))
    # Access door and a cylindrical fan with radial ribs.
    b((xf-k*.08,y+3.8*side,1.6),(.15,2.3,3.2),col)
    b((xf-k*.17,y+3.8*side,1.42),(.085,1.75,2.84),'vent')
    b((xf-k*.225,y+3.8*side,1.385),(.06,1.62,2.77),'steel')
    b((xf-k*.27,y+3.8*side,2.09),(.03,1.13,.52),'window')
    b((xf-k*.37,y+3.8*side+.61,1.1),(.19,.06,.55),'charcoal')
    b((xf-k*.48,y+3.8*side,3.18),(1.2,3,.12),'charcoal')
    b((xf-k*.35,y+3.8*side,3.08),(.09,1.3,.05),'light')
    lamp(xf-k*.8,y+3.8*side,2.7,3.3,[.86,.78,.61])
    yy=y-3.26*side
    b((xf-k*.07,yy,2.07),(.15,3.58,3.5),col)
    t((xf-k*.13,yy,2.07),(xf-k*.25,yy,2.07),1.41,'vent',40)
    g.torus((xf-k*.28,yy,2.07),1.37,.086,'steel',(0,pi/2,0),48)
    for i in range(11):
        a=2*pi*i/11
        b((xf-k*.29,yy+.79*cos(a),2.07+.79*sin(a)),(.05,1.03,.29),'steel',(a+.32,0,0),.024)
    t((xf-k*.29,yy,2.07),(xf-k*.39,yy,2.07),.37,'charcoal',20)
    for i in range(-6,7):
        b((xf-k*.4,yy,2.07+i*.213),(.036,2*math.sqrt(1.36**2-(i*.213)**2),.053),'charcoal')
    for z in [3.43,3.69]:
        t((xf-k*.16,y-6.94,z),(xf-k*.16,y+6.94,z),.076,'signal' if z<3.5 else 'steel')
    b((xf-k*.045,y,1.95),(.13,2,2.68),'pearl')
    g.text('A' if k<0 else 'B',(xf-k*.125,y,2.16),2.63,col,yaw)
    g.text('SERVICE',(xf-k*.127,y,1.12),.32,'charcoal',yaw)
    # Rooftop air processing and rail.
    for a in [-1,1]:
        b((x+a*2.2,y,h+1.49),(3.38,6,1.83),'steel',b=.09)
        b((x+a*2.2,y,h+2.44),(3.5,6.1,.2),'pearl')
        for e in [-1,1]:
            b((x+a*2.2,y+e*3.015,h+1.5),(2.8,.044,1.36),'charcoal')
            for i in range(6):b((x+a*2.2,y+e*3.05,h+.97+i*.21),(2.86,.08,.075),'steel')
        t((x+a*2.2,y-1,h+2.44),(x+a*2.2,y-1,h+3.52),.68,'concrete',24)
        t((x+a*2.2,y-1,h+3.37),(x+a*2.2,y-1,h+3.52),.76,col,24)
    for z in [h+1.3,h+1.83]:t((xf,y-6.99,z),(xf,y+6.99,z),.052,'signal')
    for j in range(8):t((xf,y-7+j*2,h+.7),(xf,y-7+j*2,h+1.83),.044,'steel')

def case(g,x,y,z,w,d,h,m):
    b=g.box;frame='rust' if m=='wood' else 'charcoal'
    for s in [-1,1]:
        for i in [-1,1]:
            b((x+s*(w/2-.08),y+i*(d/2-.08),z+h/2),(.21,.21,h+.02),frame,b=.034)
        for e in [.083,h-.078]:
            b((x,y+.5*d*s,z+e),(w,.092,.15),frame)
            b((x+.5*w*s,y,z+e),(.092,d,.15),frame)
        for j in range(1,8):
            b((x,y+d*s*.5,z+.16+(h-.32)*j/8),(w-.21,.04,.027 if m=='wood' else .064),frame if m=='wood' else m)
        b((x,y+d*.5*s,z+h*.63),(w*.38,.075,h*.23),'foam')
        for i in [-1,1]:
            b((x+w*.32*i,y+d*s*.5,z+h*.5),(.104,.104,h-.15),frame)
        for i in range(5):
            b((x+w*.5*s,y+(i-2)*d*.135,z+.5*h),(.06,.08,h-.27),m)
        for i in range(6):b((x-w*.14+i*.042,y+(d*.5+.04)*s,z+.63*h),(.018,.01,h*.13),'charcoal')
        b((x+w*.086,y+(d*.5+.04)*s,z+.63*h),(.13,.018,h*.133),'oxide')
        b((x+w*.5*s,y,z+h*.67),(.074,d*.32,h*.14),'signal')
        for i in range(3):b((x+(w*.5+.04)*s,y+(i-1)*.09,z+h*.67),(.02,.035,h*.117),'charcoal',(-.4,0,0))
    for i in [-1,1]:b((x+i*w*.32,y,z+h),(.11,d,.036),frame)

def palm(g,x,y,z,h):
    t=g.tube
    def p(u):return (x+.09*h*u*u,y+.058*h*u,z+h*u)
    for j in range(17):t(p(j/17),p((j+1.08)/17),h*(.032-j*.00068),'wood',9,h*(.029-j*.0007),smooth=False)
    c=Vector(p(1))
    for j in range(14):
        a=j*2.4
        d=Vector((cos(a),sin(a),0));u=Vector((-sin(a),cos(a),0));v=Vector((0,0,1))
        ss=.28+j*.014
        def mid(q): return c+h*(d*ss*q+v*(q*.36-(.23+j*.024)*q*q))
        for k in range(6):
            q=k/6;w=h*(.008+.068*sin(pi*(q+.12)))
            P=mid(q);Q=mid(q+1/6)
            for s in [-1,1]:
                R=(s*u+d*.62-v*.56)*w
                f= [tuple(P),tuple(Q),tuple(Q+R*.72),tuple(P+R)]
                g.add(f,[(0,1,2,3)] if s>0 else [(3,2,1,0)],'leaf' if (j+k)%3 else 'green')
def cable(g,a,b,sag):
    def pt(t):return Vector(a).lerp(Vector(b),t)-Vector((0,0,sag*4*t*(1-t)))
    for i in range(16):g.tube(pt(i/16),pt((i+1)/16),.026,'vent',6)
def decorate(g,world,lamp):
    b,t=g.box,g.tube
    # Expansion joints, utilities painted onto the apron and drainage.
    for i in range(-14,15):
        b((i*2.16,0,.001),(0.014,65.98,.002),'concrete')
        b((0,i*2.34,.001),(59.88,.016,.002),'concrete')
    for side in [-1,1]:
        for x in [5.86,18.07,28.94]:
            b((side*x,0,.005),(.105,65.5,.008),'foam')
        for i in range(16):
            b((side*5.52,-30+i*4,.006),(.068,1.83,.008),'signal')
        for y in (-23.44,23.44):
            b((side*16.8,y,.008),(22.1,.15,.008),'foam')
            for i in range(11):b((side*(8.6+i*.88),y+side*.68,.006),(.31,1.33,.006),'signal',(0,0,.6*side))
        for yy in [-17,16]:
            b((5.38*side,yy,.008),(.46,9,.008),'charcoal')
            for i in range(50):b((5.38*side,yy-4.48+i*.18,.015),(.44,.11,.009),'steel')
        for i in range(14):
            b((30*side,i*4.95-32.2,.63),(.26,.15,1.48),'charcoal')
        b((30*side,0,1.24),(.4,66,.16),'pearl')
        for height in [1.53,1.98]:t((30*side,-32,height),(30*side,32,height),.06,'signal')
        for i in range(17):t((30*side,-32+i*4,1.28),(30*side,-32+i*4,2),.045,'steel')
        for j in [-1,1]:
            y=33*j
            b((0,y,4.62),(61,.62,.26),'pearl')
            b((0,y,3.35),(61,.28,.38),'sea' if j<0 else 'oxide')
            b((0,y,1.2),(61,.32,.08),'signal')
            for i in range(13):b(((i-6)*4.92,y,2.29),(.19,.53,4.58),'steel')
            # Harbor backdrop.
            for i in range(4):
                x=side*(8+i*7)
                height=random.uniform(6,11)
                b((x,j*38,height/2),(6.8,6,height),random.choice(['pearl','concrete','chalk']),b=.12)
                b((x,j*38,height-.8),(6.89,6.3,.9),'window')
                for k in range(8):b((x+(k-3.5)*.78,j*34.8,height-.8),(.08,.15,1.),'charcoal')
                b((x,j*38,height+.16),(7.2,6.63,.32),'chalk')
        y=side*32.82
        g.text('CALDERA   /   07',(0,y,2.4),1.18,'charcoal',pi if side<0 else 0)
        # Alternative route banners.
        x=side*23
        b((x,-13.58,3.93),(9.3,.22,.86),'oxide' if side==1 else 'sea',b=.04)
        g.text('B    +    RELAY' if side==1 else 'A    +    INTAKE',(x,-13.701,3.93),.88,'foam')
        for j in range(6):b((x-3.3+j*1.31,-12,3.65),(.16,2.97,.08),'light' if j in [1,4] else 'steel')
        for j in range(5):
            t((x-4.3,-13.1+j*.55,4.49),(x+4.3,-13.1+j*.55,4.49),.22,'oxide' if side==1 else 'cyan')
        for x1 in [18.85,27.11]:
            t((side*x1,-13.84,.28),(side*x1,-13.84,4.5),.18,'steel')
            for j in [.5,2.67,4.3]:t((side*x1,-13.84,j),(side*x1,-13.84,j+.13),.207,'signal')
        # Objective pad.
        x=22*side;z=1.27 if side<0 else .011
        col='sea' if side<0 else 'oxide'
        g.torus((x,5,z),4.6,.078,col,n=72)
        for j in range(32):
            a=j*pi/16
            b((x+4.27*cos(a),5+4.27*sin(a),z+.026),(.28,.064,.012),col,(0,0,a))
        g.text('B' if side>0 else 'A',(x,2.61,z+.026),2.6,col,angle=0)
        # Elevated sign towers on outer breakwater.
        x=side*31.8
        b((x,5,4.83),(1,6.4,10),'pearl',b=.16)
        b((x-.5*side,5,5.3),(.18,5.5,7.8),col)
        g.text('B' if side>0 else 'A',(x-.606*side,5,6.2),6.35,'foam',-side*pi/2)
        g.text('SECTOR   0'+('2' if side>0 else '1'),(x-.61*side,5,3.23),.65,'foam',-side*pi/2)
        t((x,5,9.55),(x,5,13.28),.19,'charcoal')
        t((x,5,13.1),(x,5,13.48),.24,'light')
        # Mid shield.
        x=-1.75*side;y=7*side+1
        b((x,y,3.17),(6.95,2.03,.17),'pearl',b=.043)
        b((x,y,.23),(6.87,1.96,.46),'charcoal')
        for s in [-1,1]:
            b((x+3.13*s,y,1.77),(.17,1.91,2.64),'steel')
            g.text('07',(x+1.72*side,y+.917*s,1.85),2.65,'foam',pi if s>0 else 0)
            for i in range(9):
                b((x-1.19*side,y+.927*s,.86+i*.234),(3,.085,.125),'deep' if side<0 else 'rust')
            for z1 in [.34,2.87]:b((x+2.27*s,y,z1),(1.2,1.97,.08),'signal')
    # Glass sky bridge holding a dispatch booth.
    for s in [-1,1]:
        b((0,17+s*2.02,5.4),(12.7,.1,1.85),'window')
        b((0,17+s*2.08,5.4),(12.64,.02,1.79),'glass')
        for j in range(13):b((j*1.04-6.24,17+s*2.14,5.46),(.08,.18,2.12),'foam')
        b((0,17+s*2.18,6.71),(13,.41,.24),'pearl')
        b((0,17+s*2.1,4.15),(13,.27,.31),'signal')
    for i in range(-3,4): b((i*1.84,17,3.92),(.16,4,.14),'steel')
    # Rungs to upper platform.
    for y in [4.65,5.35]:t((-17.5,y,0),(-17.5,y,1.56),.037,'signal')
    for j in range(5):t((-17.46,4.62,.22+.28*j),(-17.46,5.38,.22+.28*j),.034,'steel')
    # A freestanding beacon and wind monitoring station above the bridge.
    x,y=3.56,17.14
    t((x,y,3.75),(x,y,16.6),1.54,'chalk',36,1.11)
    for z in [10.4,14.4]:
        t((x,y,z),(x,y,z+1.35),1.59-.029*(z-4),'oxide',36,1.6-.029*(z-4))
    t((x,y,16.47),(x,y,16.84),2.09,'charcoal',36)
    t((x,y,16.8),(x,y,18.76),1.16,'window',18)
    t((x,y,18.69),(x,y,19.81),1.66,'oxide',36,.12)
    t((x,y,19.56),(x,y,21.19),.055,'vent')
    for i in range(18):
        a=i*2*pi/18
        for r,h in ((1.17,18.74),(2.,17.75)):
            t((x+r*cos(a),y+r*sin(a),16.75),(x+r*cos(a),y+r*sin(a),h),.036,'charcoal',6)
    g.torus((x,y,17.75),2,.04,'signal');g.torus((x,y,17.15),2,.03,'signal')
    for y0 in [-20.32,-12.04,10.2,22]:
        for k in range(3):cable(g,(-6.85,y0,8.34+.27*k),(6.85,y0+1.4,9.61-.14*k),1.9+.29*k)
    for k in [-1,1]:
        for i in range(8):
            x=k*random.uniform(31.5,35.5); y=-30+8.5*i
            palm(g,x,y,-1,random.uniform(7.6,11.8))
        for i in range(5):palm(g,random.uniform(-28,28),k*34,-1,random.uniform(9,16))
        # Tall palms rooted on planted rooftop garden terraces.
        for y0 in [-19,-10,11]:
            palm(g,k*8.72,y0,7.4,random.uniform(4.3,6.5))
        for i in range(4):
            x=k*(49+i*18);y=19-i*14
            z=random.uniform(13.,23.)
            t((x,y,-2),(x,y,z),.84,'pearl',18,.37)
            for j in range(3):
                a=i+j*2*pi/3
                g.prism([(-.29,0),(.29,0),(.48,3),(.12,8.2),(-.1,8.6),(-.36,3)],.24,'foam',(x-1,y,z),(a,0,0))
            t((x-1.5,y,z),(x+1.1,y,z),.62,'chalk',12)
    b((0,0,-2.5),(390,390,.1),'water')
    for i in range(39):
        a=2*pi*i/39;r=random.uniform(106,160)
        t((r*cos(a),r*sin(a),-8),(r*cos(a)+8,r*sin(a),random.uniform(5,32)),random.uniform(19,58),'distance',9,random.uniform(1,10),smooth=False)
