"""First-person field clothing. The cuff is fitted in the forearm's local
basis. All parts here become vertex groups of the two actual hand skins."""
from kit import *


def section(direction, normal=(0, 0, 1)):
    """Right, forward, up in garment space."""
    y=direction.normalized()
    x=y.cross(Vector(normal)).normalized()
    return Matrix((x,y,x.cross(y))).transposed()


def materials():
    mat('ripstop','29485c',.86,.02,5)
    mat('fold','193243',.81,.01,5)
    mat('seam','567682',.72,.04,5)
    mat('woven','252f37',.85,.07,5)
    mat('web','576363',.81,.03,5)
    mat('impact','383f43',.64,.13,5)
    mat('piping','b8c0a5',.74,.08,5)
    mat('dial','07333a',.34,.16,2)
    mat('glint','70eadc',.44,.1,0,.8)


def fabric(mesh,side,start,end):
    """One continuous sleeve with angled tension folds and a reinforced seam."""
    delta=end-start
    n=24
    basis=section(delta)
    # Rotate around the forward axis, with the wrist narrowing into the ribbing.
    angles=[i*2*pi/n for i in range(n)]
    def point(t,a,h=0):
        r=.081-.023*t
        wrinkle=.0036*sin(t*8*pi+1.85*sin(a*2)+side*a)+.0024*sin(19*pi*t+2.34*cos(a))
        r+=wrinkle*sin(pi*t)**.35+h
        return (r*cos(a),delta.length*t,-r*.882*sin(a)+.003*sin(2*a+t*3))
    rings=[[point(j/30,a) for a in angles] for j in range(31)]
    mesh.rings(rings,'ripstop',start,basis,True)
    # Double topstitching along one bias line. Leave the end of the sleeve soft.
    rows=[]
    for j in range(31):
        t=j/30
        angle=-pi/2+side*(.28+.14*sin(t*3))
        rows.append([point(t,angle+da,h) for da,h in [(-.07,.001),(-.06,.002),(.06,.002),(.07,.001)]])
    # An open strip follows the sleeve silhouette instead of a separate cylinder.
    verts=sum(rows,[])
    mesh.add(verts,[(j,j+1,j+5,j+4) for j in range(120) if j%4!=3],'fold',start,basis,True)
    for i in range(1,30,2):
        mesh.tube(start+basis@Vector(rows[i][1]),start+basis@Vector(rows[i+1][1]),.00083,'seam',5)


def arm(mesh,k,elbow,wrist):
    materials()
    d=(wrist-elbow).normalized()
    basis=section(d)
    fabric(mesh,k,elbow,wrist-d*.109)
    # Each ring overlaps the cloth underneath with a different textile finish.
    for lo,hi,rad,r2,finish in [
        (-.133,-.104,.064,.06,'fold'),(-.115,-.101,.061,.06,'ripstop'),
        (-.104,-.026,.059,.048,'woven'),(-.103,-.096,.0595,.0595,'rubber'),
        (-.097,-.041,.059,.054,'web'),(-.092,-.086,.059,.059,'rubber'),
        (-.05,-.043,.056,.055,'rubber'),(-.041,-.029,.055,.053,'copper'),
        (-.031,.012,.052,.048,'knit')]:
        mesh.tube(wrist+d*lo,wrist+d*hi,rad,finish,24,r2,.0018)
    for i in range(5):
        p=wrist+d*(-.026+i*.006)
        mesh.tube(p,p+d*.004,.052-i*.0006,'woven',24,bevel=.0013)
    if k<0:
        computer(mesh,wrist-d*.069,basis)


def computer(mesh,origin,basis):
    """Rubber bumpers, field radio status, two lugs and inset luminous rotor."""
    def local(x,y,z):
        return origin+basis@Vector((x,y,z))
    def slab(c,size,matname,edge=.0013,turn=0):
        mesh.box(local(*c),size,matname,basis@Matrix.Rotation(turn,3,'Z'),edge)
    for sign in [-1,1]:
        slab((sign*.036,0,.046),(.015,.049,.015),'rubber',.003)
        slab((sign*.041,0,.05),(.009,.031,.012),'receiver',.002)
        for j in range(4):
            slab((sign*.041,.014-j*.009,.056),(.009,.003,.003),'carbon')
    slab((0,0,.054),(.077,.066,.016),'rubber',.005)
    slab((0,0,.061),(.073,.061,.011),'receiver',.0045)
    slab((0,0,.066),(.068,.055,.004),'port',.0019)
    slab((-.004,0,.068),(.051,.044,.0015),'dial',.0006)
    for side in [-1,1]:
        for sign in [-1,1]:
            mesh.tube(local(.029*side,.023*sign,.067),local(.029*side,.023*sign,.069),.002,'nickel',8)
    for j in range(3):
        slab((.026,.013-j*.012,.069),(.004,.008,.003),'copper' if j==0 else 'rubber')
    center=(-.01,0)
    mesh.torus(local(*center,.069),.015,.0012,'enamel',basis,22,5)
    for j in range(10):
        a=pi*(.15+j*.172)
        slab((center[0]+.0145*cos(a),.0145*sin(a),.070),(.004,.0025,.0014),'glint' if j<8 else 'nickel',0,a)
    for x in (-.014,-.007):
        slab((x,0,.070),(.003,.013,.0018),'glint',0,-.42)
    for j in range(4):
        slab((.014,.013-j*.008,.070),(.01 if j<2 else .007,.003,.0014),'copper' if j==0 else 'piping',0)


def palm(mesh,center,k,cup):
    """Pad of the palm and a flexible TPU guard across the metacarpals."""
    # Boxier shape over the knuckles. The heel tapers under the wrist cuff.
    def power(x):
        return math.copysign(abs(x)**.76,x)
    rows=[]
    for y,w,h,drop,splay in [
        (-.080,.021,.021,-.031,.017),
        (-.065,.037,.035,-.026,.014),
        (-.043,.040,.043,-.019,.013),
        (-.015,.037,.047,-.011,.008),
        (.017,.035,.046,.000,.003),
        (.034,.032,.039,.005,.000),
        (.044,.024,.03,.007,.000),
        (.049,.016,.019,.007,.0)]:
        rows.append([(w*power(cos(a))+splay*k,y,drop-h*power(sin(a))) for a in [i*2*pi/20 for i in range(20)]])
    mesh.rings(rows,'woven',center,smooth=True)
    # The long gun support grip cups the fore-end from below.
    angle=.32 if cup else .18
    edge=Euler((angle,-k*.12,.105*k)).to_matrix()
    def pad(c,d,m,b=.003,roll=0):
        mesh.box(center+edge@Vector((k*c[0],c[1],c[2])),d,m,edge@Matrix.Rotation(roll,3,'X'),b)
    pad((.04,-.015,-.008),(.015,.079,.062),'rubber',.006)
    pad((.044,-.013,-.008),(.013,.072,.054),'impact',.0055)
    for j in range(3):
        pad((.051,.006-.021*j,-.005),(.007,.017,.038-.003*j),'carbon',.0028,.18)
        pad((.054,.008-.021*j,-.005),(.003,.004,.026-.003*j),'woven',.0011,.18)
    pad((.046,-.019,.019),(.006,.054,.004),'web',.001)
    pad((.048,-.033,.019),(.004,.015,.004),'copper',.001)
    mesh.sphere(center+Vector((.022*k,-.021,.016)),(.022,.038,.029),'knit',14,9,(.24,0,0))


def digit(mesh,a,b,r,thumb,distal,k,cup):
    """Rounded textile joint with a separately chamfered outer pad."""
    dy=b-a
    outer=(k,0,.1) if thumb or not cup else (0,-.14,-1)
    if dy.normalized().cross(Vector(outer)).length<.3:
        outer=(0,0,1)
    basis=section(dy,outer)
    width=1 if thumb else .97
    stages=[(-.57,.69),(-.15,1.),(.37,1.03),(.91,.89),(1.,.85)]
    rows=[]
    for fraction,rad in stages:
        y=fraction*r if fraction<0 else fraction*dy.length
        rows.append([(r*rad*width*cos(a),y,-r*rad*sin(a)) for a in [i*2*pi/12 for i in range(12)]])
    mesh.rings(rows,'impact' if thumb else 'woven',a,basis,True)
    mesh.sphere(b,(r*.86,r*.87,r*.82),'rubber' if distal else 'knit',10,7,basis)
    def patch(x,y,z,w,h,t,m):
        mesh.box(a+basis@Vector((x*r,y*dy.length,z*r)),(w*r,h*dy.length,t*r),m,basis,.0027)
    if dy.length>.019:
        patch(0,.47,.87,1.47,.72,.42,'rubber')
        patch(0,.45,1.04,1.27,.58,.27,'palm' if thumb else 'impact')
    if thumb:
        for j in range(3):
            patch(0,.32+j*.14,1.18,.93,.047,.09,'knit')
        patch(.63,.39,1.,.15,.48,.24,'web')
        if distal:
            patch(0,.76,1.06,.65,.067,.13,'copper')
