"""Uniform tailoring for the Caldera crews. Metres, +Y faces the camera.
Each piece is appended before the corresponding bone's bind() in operators.py.
Cross sections and sewn panels share their major landmarks across LODs.
"""
from math import sin,cos,pi,copysign
from mathutils import Vector
from kit import mat

TAU=2*pi
X=Vector((1,0,0))
Y=Vector((0,1,0))
Z=Vector((0,0,1))

def palette(team):
    # Neutral bases and a few uninterrupted crew-colour elements.
    def dye(key,cold,warm,r=.7,m=0.,layer=5):
        mat(key,warm if team else cold,r,m,layer)
    dye("webbing","52615f","847256",.87)
    dye("seam","83908a","af9d7c",.79)
    dye("shell","32454e","643f32",.57,.22,2)
    dye("textile","384951","6d5441",.78)
    dye("ripstop","465765","866446",.8)
    dye("carrier","223640","483a32",.74)
    dye("loop","263638","564437",.87)
    dye("visor","166d77","aa5a17",.155,.76,0)
    dye("visor_glint","85c5c3","eaa452",.26,.44,0)
    dye("paintstripe","2ea995","d76522",.48,.13,2)
    dye("idcloth","205d63","a64923",.83)
    mat("binding","11171b",.79,.02,5)
    mat("graphite","263139",.47,.23,2)
    mat("titanium","586364",.36,.65,2)
    mat("cord","1f292c",.81,.033,5)
    mat("stencil","dedcca",.88,.0,5)
    mat("oleophobic","102a30",.16,.65)
    mat("oxblood","962e22",.66,0,5)
    mat("heatshield","635749",.56,.32,2)

def power(x,p):
    return copysign(abs(x)**p,x)

def loft(g,rows,m,n=16,squareness=.88,roughness=0.):
    # Each row describes the centre and local half axes of a garment pattern.
    rings=[]
    for j,(z,x,y,w,d) in enumerate(rows):
        row=[]
        for i in range(n):
            a=i*TAU/n
            f=roughness*(.47*sin(a*3+j*.7)+.34*sin(a*7+j*.48)+.19*cos(a*5-1.1*j))
            row.append((x+w*power(cos(a),squareness)*(1.+f),
                        y+d*power(sin(a),squareness)*(1.+f),
                        z+f*.075*sin(j*.88)))
        rings.append(row)
    g.rings(rings,m,smooth=True)

def piping(g,points,radius,m,n=6,closed=False):
    """Smooth tapered round cross-section along a non-self-intersecting hem."""
    pts=[Vector(p) for p in points]
    prev=None
    rings=[]
    for i,p in enumerate(pts):
        start=pts[i-1] if closed or i else p
        end=pts[(i+1)%len(pts)] if closed or i+1<len(pts) else p
        axis=(end-start).normalized()
        if prev is None:
            prev=axis.orthogonal().normalized()
        a=(prev-axis*prev.dot(axis)).normalized()
        if a.length<.5:a=axis.orthogonal().normalized()
        b=axis.cross(a)
        r=radius[i] if isinstance(radius,list) else radius
        rings.append([tuple(p+(a*cos(k*TAU/n)+b*sin(k*TAU/n))*r) for k in range(n)])
        prev=a
    if closed:rings.append(rings[0])
    g.rings(rings,m,smooth=True,caps=not closed)

def band(g,path,width,depth,m,side=X):
    # Ribbon on a curved surface. Side is the weft spanning its width.
    points=list(map(Vector,path))
    rows=[]
    for j,p in enumerate(points):
        axis=(points[min(j+1,len(points)-1)]-points[max(0,j-1)]).normalized()
        z=axis.cross(side).normalized()
        x=z.cross(axis)
        w=width[j] if isinstance(width,list) else width
        rows.append([tuple(p+x*(i*w*.5)+z*(k*depth*.5))
                     for i,k in [(-1,-1),(1,-1),(1,1),(-1,1)]])
    g.rings(rows,m)

def dome(g,team,hi):
    # An asymmetric high-cut helmet. Lift the rim over each ear, give the
    # crown a flatter front and carry it lower over the occiput.
    n=32 if hi else 12
    def pos(a,h,scale,rim,offset=0.):
        x=cos(a);f=sin(a)
        rise=.016*f+.031*max(0.,f)+.018*abs(x)**6 - .016*max(0.,-f)
        return (x*(scale*.131+offset),
                .038+f*(scale*(.166 if f>0 else .148)+offset),
                h+rise*rim)
    profile=[(1.631,.91,1),(1.638,1.005,1),(1.657,1.023,.97),
             (1.696,1.,.72),(1.731,.94,.36),(1.759,.813,.18),
             (1.781,.595,.066),(1.793,.338,0),(1.797,.147,0)]
    if not hi:profile=[profile[i] for i in [0,2,3,5,6,8]]
    g.rings([[pos(i*TAU/n,*row) for i in range(n)] for row in profile],"shell",smooth=True)
    lower=[(1.63,.955,1),(1.633,1.,1),(1.648,1.03,1),(1.652,1.015,1)]
    g.rings([[pos(i*TAU/n,*row) for i in range(n)] for row in lower],"binding",smooth=True)
    if not hi:return
    for k in [-1,1]:
        # Curved accessory rail, woven retention strap and a reflective slash.
        side=0 if k>0 else pi
        edge=[pos(side+k*v,1.665,1.015,.95,.003) for v in [-.82,-.6,-.31,0,.26,.48,.67]]
        piping(g,edge,.011,"graphite",7)
        for v in [-.67,-.35,.18,.54]:
            anchor=Vector(pos(side+k*v,1.665,1.015,.95,.003))
            g.tube(anchor+X*(k*.008),anchor+X*(k*.014),.0053,"titanium",7,bevel=.001)
        path=[(k*.056,-.090,1.648),(k*.068,-.077,1.702),(k*.068,-.047,1.739),
              (k*.064,-.005,1.773),(k*.058,.034,1.789),(k*.058,.09,1.777),
              (k*.063,.135,1.749),(k*.069,.166,1.708)]
        band(g,path,.027,.006,"loop")
        band(g,[(x,y,z+.004)for x,y,z in path[3:6]],.014,.003,"paintstripe")
        # High density fabric covers and vent fins.
        for j in range(4):
            a=side+k*(-.45+j*.25)
            p=pos(a,1.703,.998,.72,.001)
            g.box(p,(.008,.023,.012),"binding",(.24,0,a),.002)
        g.box((k*.073,-.083,1.682),(.04,.012,.02),"paintstripe",(.4,0,k*.42),.004)
    # Rear goggle keeper with a split webbing tab.
    g.box((0,-.108,1.643),(.098,.032,.054),"graphite",(.19,0,0),.008)
    for k in [-1,1]:
        g.box((k*.021,-.124,1.65),(.012,.008,.048),"webbing",(.24,0,0),.003)
    # Distinct civilian rescue ridge and high-cut survey mount.
    if team:
        band(g,[(0,-.112,1.667),(0,-.088,1.73),(0,-.053,1.768),
                (0,-.005,1.792),(0,.05,1.800),(0,.115,1.782),
                (0,.161,1.747),(0,.196,1.699)],.047,.014,"panel")
    else:
        g.box((0,.198,1.715),(.079,.025,.061),"graphite",(.54,0,0),.01)
        g.box((0,.211,1.714),(.05,.012,.041),"port",(.54,0,0),.005)
        for k in [-1,1]:
            g.box((k*.027,.215,1.717),(.008,.011,.045),"titanium",(.54,0,0),.002)
        g.box((0,.219,1.707),(.031,.011,.008),"webbing",(.54,0,0),.002)

def head(g,team,hi):
    n=18 if hi else 8
    loft(g,[(1.475,0,.061,.052,.063),(1.5,0,.074,.066,.086),
            (1.536,0,.069,.081,.102),(1.572,0,.061,.096,.113),
            (1.612,0,.054,.104,.12),(1.663,0,.043,.108,.128),
            (1.718,0,.045,.102,.104),(1.762,0,.044,.072,.088)],
         "knit",n,.79,.035)
    dome(g,team,hi)
    # Wraparound goggles, with the seal, frame and mirrored lens following the
    # same ridge over the nose. Separate ribs limit the highlight to the bevels.
    def lens(u):
        v=abs(u)
        x=.118*u
        y=.21-.048*v*v-.032*v**5
        top=1.673-.009*v**3-.009*v**8
        bottom=1.599+.024*max(0,1.-v*3.2)+.011*v*v+.015*v**8
        return x,y,top,bottom
    for material,scale,extra,depth,shift in [
        ("binding",1.075,.012,.035,-.018),("graphite",1.034,.006,.024,-.005),
        ("visor",1.,0.,.009,.002)]:
        rows=[]
        for j in range(n+1):
            x,y,top,low=lens(2*j/n-1)
            y+=shift;top+=extra;low-=extra;x*=scale
            rows.append([(x,y-depth,low),(x,y-.002,low),(x,y,low+.003),
                         (x,y+.001,top-.003),(x,y-.003,top),(x,y-depth,top)])
        g.rings(rows,material,smooth=True)
    if hi:
        for k in (-1,1):
            line=[]
            for j in range(8):
                x,y,top,_=lens(k*(.13+.097*j))
                line.append((x,y+.0035,top-.005-.0012*j))
            piping(g,line,[.0006,.001,.0012,.001,.001,.0008,.0007,.00048],"visor_glint",5)
            x,y,z,_=lens(k*.93)
            g.box((x,y+.001,1.641),(.018,.033,.036),"binding",(0,.025,-k*.42),.005)
        g.box((0,.211,1.614),(.025,.016,.021),"rubber",(-.38,0,0),.005)
    # Wrap the angular lower guard around the jaw. A more compact single
    # filter on Cinder, split side filters on Sounder.
    loft(g,[(1.497,0,.144,.042,.03),(1.507,0,.137,.072,.058),
            (1.534,0,.14,.096,.071),(1.571,0,.144,.094,.074),
            (1.589,0,.151,.069,.059),(1.607,0,.168,.041,.044),
            (1.623,0,.184,.019,.034)],"shell" if not team else "graphite",n,.65)
    if team:
        p=Vector((0,.2,1.552))
        axis=Vector((0,.944,-.33))
        for start,end,r,m in [(0,.019,.049,"binding"),(.018,.032,.046,"panel"),
                              (.032,.041,.043,"rubber"),(.04,.044,.031,"port")]:
            g.tube(p+axis*start,p+axis*end,r,m,n)
        if hi:
            for j in range(-2,3):
                g.box((0,.242+j*.0028,1.538+j*.008),(.054-.006*abs(j),.005,.003),"titanium",(-.33,0,0))
    else:
        g.box((0,.212,1.558),(.077,.023,.071),"rubber",(-.17,0,0),.008)
        if hi:
            for j in range(-2,3):
                g.box((0,.225+.002*j,1.555+j*.011),(.065-.005*abs(j),.009,.004),"graphite",(-.17,0,0),.001)
    for k in [-1,1]:
        if not team:
            p=Vector((k*.071,.18,1.552))
            axis=Vector((k*.46,.87,-.17))
            for start,end,r,m in [(0,.024,.039,"binding"),(.022,.037,.038,"titanium"),
                                  (.037,.04,.034,"graphite"),(.041,.043,.029,"port")]:
                g.tube(p+axis*start,p+axis*end,r,m,n)
            if hi:
                for j in range(-2,3):
                    g.box(p+axis*.044+Z*j*.008,(.047-.005*abs(j),.004,.003),"graphite",(-.14,0,-k*.48))
        # Elliptical earcups with a suspension band.
        g.sphere((k*.118,.032,1.605),(.037,.058,.074),"binding",n,9 if hi else 4)
        g.sphere((k*.138,.032,1.607),(.021,.052,.063),"shell",n,9 if hi else 4)
        if hi:
            g.tube((k*.151,.026,1.609),(k*.163,.026,1.609),.033,"graphite",16,bevel=.003)
            g.tube((k*.163,.026,1.609),(k*.166,.026,1.609),.02,"paintstripe",12)
            piping(g,[(k*.132,-.012,1.69),(k*.152,-.012,1.656),
                      (k*.158,-.004,1.624),(k*.158,.025,1.606),
                      (k*.154,.066,1.63),(k*.138,.076,1.665)],.004,"titanium",6)
            band(g,[(k*.113,.017,1.542),(k*.107,.048,1.519),(k*.073,.124,1.5),
                    (k*.043,.162,1.49),(0,.16,1.49)],.026,.008,"webbing",Z)
    if hi:
        # Flexible comms boom.
        k=1 if team else -1
        piping(g,[(k*.149,.054,1.585),(k*.157,.107,1.578),(k*.151,.169,1.56),
                  (k*.123,.215,1.545),(k*.088,.243,1.537),(k*.046,.249,1.535)],.004,"cord",7)
        g.sphere((k*.043,.25,1.535),(.022,.013,.012),"knit",12,6)
def pouch(g,point,dx,dy,dz,hi,m="textile",flap=True):
    """Soft rectangular gusset pouch with a rolled flap and a pull tab."""
    x,y,z=point
    def profile(level,w,d,front=0):
        return z+level*dz, x, y+front*dy, dx*w*.5,dy*d*.5
    rows=[profile(-.50,.74,.73),profile(-.43,.93,.93),profile(-.19,.97,1.01),
          profile(.17,1.,1.),profile(.38,.91,.96),profile(.46,.84,.76)]
    loft(g,rows if hi else rows[::2],m,12 if hi else 7,.33,.025)
    if flap:
        loft(g,[profile(.12,.86,1.08,.04),profile(.2,1.01,1.075,.04),
                profile(.42,1.04,1.),profile(.5,.9,.72)],"webbing",12 if hi else 7,.36,.02)
    if not hi:return
    g.box((x,y+dy*.526,z),(dx*.24,.008,dz*.65),"binding",b=.003)
    g.box((x,y+dy*.576,z+dz*.087),(dx*.29,.013,.035),"graphite",b=.003)
    g.box((x,y+dy*.666,z+dz*.093),(dx*.16,.004,.018),"loop",b=.001)
    for f in [-1,1]:
        g.box((x+f*dx*.285,y+dy*.511,z-dz*.13),(.002,.002,dz*.45),"seam")
    if not flap:
        g.box((x,y,z+.45*dz),(dx*.77,dy*.88,dz*.27),"graphite",b=.006)
        g.box((x,y,z+.555*dz),(dx*.82,dy*.94,dz*.075),"rubber",b=.003)
        piping(g,[(x-.27*dx,y+dy*.49,z+.2*dz),(x,y+.58*dy,z+.43*dz),
                  (x,y+.42*dy,z+.62*dz),(x,y-.47*dy,z+.62*dz)],.003,"cord",5)

def waist(g,team,hi):
    n=18 if hi else 9
    loft(g,[(.775,0,-.012,.139,.088),(.811,0,-.014,.174,.135),
            (.847,0,-.005,.19,.142),(.882,0,-.006,.188,.137),(.94,0,0,.172,.124),
            (.993,0,.003,.159,.11)],"textile",n,.86,.042)
    loft(g,[(.905,0,0,.186,.136),(.916,0,0,.197,.143),
            (.955,0,0,.193,.143),(.967,0,0,.182,.134)],"binding",n,.84)
    loft(g,[(.914,0,0,.197,.143),(.946,0,0,.195,.145)],"loop",n,.84)
    g.box((0,.149,.934),(.082,.024,.05),"graphite",b=.009)
    for k in [-1,1]:
        g.box((k*.19,-.021,.91),(.064,.127,.147),"carrier",b=.015 if hi else 0)
        g.box((k*.189,-.021,.961),(.071,.136,.05),"webbing",b=.011 if hi else 0)
        if hi:
            g.box((k*.025,.163,.934),(.016,.009,.025),"binding",b=.002)
            g.box((k*.225,-.021,.927),(.01,.027,.065),"binding",b=.004)
            g.box((k*.232,-.021,.935),(.008,.034,.027),"graphite",b=.003)
            for j in range(4):
                a=k*(.32+.254*j)
                g.box((.196*sin(a),.147*cos(a),.938),(.027,.021,.06),"webbing",(0,0,-a),.005)
    if hi:
        g.box((0,.162,.934),(.022,.016,.027),"heatshield",b=.005)
        pouch(g,(.122,.128,.897),.077,.049,.097,True,"carrier")
        for k in [-1,1]:
            g.tube((-.116+k*.018,.122,.838),(-.116+k*.018,.122,.988),.017,"graphite",10)
            g.tube((-.116+k*.018,.122,.957),(-.116+k*.018,.122,.985),.018,"oxblood",10)
        g.box((-.116,.148,.9),(.075,.024,.095),"carrier",b=.008)

def spine(g,hi):
    # Soft shell jacket with compression bands where the belt tensions the hem.
    rows=[(.95,0,.001,.159,.12),(.97,0,.003,.185,.136),
          (.99,.004,.005,.189,.138),(1.008,-.004,.005,.177,.127),
          (1.034,0,0,.187,.138),(1.056,0,.004,.175,.131),
          (1.095,0,.008,.19,.137),(1.167,0,.011,.197,.135),(1.245,0,.014,.213,.133)]
    loft(g,rows if hi else rows[::2],"ripstop",20 if hi else 9,.85,.064 if hi else .02)
    loft(g,[(1.025,0,.001,.19,.131),(1.045,0,.006,.2,.143),
            (1.148,0,.014,.216,.146),(1.188,0,.02,.212,.14)],"carrier",16 if hi else 9,.72)
    if hi:
        for j in range(3):
            z=1.046+j*.036
            loft(g,[(z,0,.003+j*.004,.202+j*.007,.149),
                    (z+.018,0,.004+j*.004,.205+j*.007,.148)],"loop",18,.72)

def carrier(g,team,hi):
    n=18 if hi else 10
    loft(g,[(1.155,0,.015,.204,.132),(1.27,0,.024,.226,.143),
            (1.339,0,.019,.245,.12),(1.387,0,.014,.242,.118),
            (1.432,0,.024,.198,.109),(1.468,0,.032,.105,.077)],"ripstop",n,.86,.046)
    # Body-hugging tapered front and back plates.
    loft(g,[(1.061,0,.118,.142,.033),(1.077,0,.117,.174,.048),
            (1.247,0,.127,.186,.056),(1.346,0,.13,.168,.052),
            (1.406,0,.122,.121,.044),(1.416,0,.121,.093,.032)],"carrier",n,.44)
    loft(g,[(1.055,0,-.099,.141,.038),(1.079,0,-.102,.175,.057),
            (1.316,0,-.097,.182,.061),(1.416,0,-.081,.131,.041)],"carrier",n,.39)
    for k in [-1,1]:
        path=[(k*.137,-.147,1.247),(k*.13,-.13,1.367),(k*.124,-.067,1.432),
              (k*.115,-.011,1.455),(k*.121,.058,1.451),(k*.133,.121,1.423),
              (k*.14,.157,1.376),(k*.149,.172,1.321),(k*.146,.171,1.227)]
        band(g,path,.074,.029,"loop")
        band(g,[(x,y*1.048,z+.01) for x,y,z in path[2:7]],.052,.021,"webbing")
        if hi:
            for j in [-1,1]:
                piping(g,[(x+j*.018,y*1.063,z+.02)for x,y,z in path[2:6]],.00165,"seam",4)
            g.box((k*.139,.185,1.358),(.071,.021,.058),"binding",(.23,0,k*.11),.006)
            g.box((k*.139,.197,1.358),(.043,.011,.04),"graphite",(.23,0,k*.11),.005)
            for j in [-1,1]:
                g.box((k*.139,.204,1.355+j*.014),(.028,.007,.005),"webbing")
            for j in range(4):
                g.box((k*.144,.184,1.238+.026*j),(.052,.012,.015),"webbing",b=.003)
    # Stitched identification panels and modular webbing.
    g.box((0,.183,1.333),(.202,.014,.074),"binding",(.1,0,0),.005)
    g.box((0,.193,1.333),(.186,.011,.057),"idcloth",(.1,0,0),.003)
    for j in range(3):
        g.box((0,.189,1.226+.026*j),(.237,.017,.017),"loop",b=.004 if hi else 0)
    if hi:
        g.text("C I N D E R" if team else "S O U N D E R",(0,.203,1.337),.030 if team else .026,"stencil",pi)
        for j in [-1,1]:
            g.box((0,.202,1.334+j*.022),(.17,.003,.002),"seam")
        for i in range(-3,4):
            g.box((i*.035,.201,1.254),(.006,.008,.069),"textile")
        # Side radio wire and push-to-talk module.
        piping(g,[(-.142,-.211,1.358),(-.159,-.158,1.425),(-.158,-.047,1.47),
                  (-.16,.064,1.456),(-.176,.164,1.398),(-.177,.206,1.302)],.004,"cord",7)
        g.box((-.166,.196,1.287),(.047,.034,.068),"graphite",b=.007)
        g.box((-.166,.214,1.288),(.029,.008,.035),"binding",b=.003)
        g.box((-.166,.218,1.308),(.02,.007,.005),"paintstripe")
    for j in [-1,0,1]:
        pouch(g,(.102*j,.174-abs(j)*.009,1.129),.098,.08,.153,hi,"carrier" if not j else "textile",j==0)
    if hi:
        pouch(g,(-.184,.105,1.14),.075,.08,.177,hi,"carrier")
        g.box((.178,.116,1.198),(.083,.051,.163),"loop",b=.013)
        for j in range(2):
            g.box((.177,.146,1.175+j*.052),(.086,.015,.028),"webbing",b=.004)
    # Curved hydration pack with horizontal compression straps.
    loft(g,[(1.071,0,-.165,.115,.054),(1.1,0,-.178,.145,.078),
            (1.28,0,-.171,.149,.079),(1.357,0,-.156,.126,.073),
            (1.391,0,-.123,.099,.056)],"textile",n,.48,.03)
    g.box((0,-.252,1.265),(.201,.019,.1),"idcloth",(-.12,0,0),.009 if hi else 0)
    if hi:
        g.text("C I N D E R" if team else "S O U N D E R",(0,-.271,1.265),.028,"stencil")
        for k in [-1,1]:
            path=[(k*.098,-.174,1.088),(k*.113,-.243,1.128),(k*.111,-.253,1.258),
                  (k*.103,-.225,1.336),(k*.079,-.183,1.383)]
            band(g,path,.031,.015,"webbing")
            g.box((k*.111,-.264,1.205),(.044,.021,.038),"binding",b=.005)
            for j in range(4):
                x=k*.049
                g.box((x,-.258,1.11+j*.024),(.093,.017,.013),"loop",b=.003)
        piping(g,[(-.076,-.139,1.353),(-.063,-.154,1.409),(0,-.16,1.41),
                  (.063,-.154,1.409),(.076,-.139,1.353)],.01,"binding",8)
        # Radio pack.
        g.box((-.148,-.157,1.298),(.064,.088,.195),"graphite",b=.009)
        g.box((-.148,-.16,1.259),(.072,.091,.142),"loop",b=.009)
        g.tube((-.15,-.164,1.376),(-.151,-.165,1.439),.012,"binding",9)
        g.tube((-.151,-.165,1.432),(-.185,-.183,1.701),.006,"graphite",8,.004)
        g.tube((-.18,-.181,1.675),(-.185,-.183,1.701),.006,"paintstripe",8)

def collar(g,hi):
    loft(g,[(1.391,0,.024,.094,.086),(1.444,0,.035,.087,.082),
            (1.536,0,.057,.078,.074),(1.571,0,.061,.077,.071)],"knit",16 if hi else 8)
    rows=[(1.405,0,.037,.098,.082),(1.427,.003,.039,.138,.117),
          (1.441,-.008,.032,.134,.123),(1.452,-.004,.038,.117,.111),
          (1.475,.003,.037,.128,.122),(1.493,0,.041,.118,.096),
          (1.51,0,.037,.109,.093),(1.517,0,.04,.095,.08)]
    loft(g,rows if hi else rows[::2],"textile",18 if hi else 9,.9,.084 if hi else .02)
def tube_axes(a,b,k):
    axis=(b-a).normalized()
    u=(X*k-axis*axis.dot(X*k)).normalized()
    v=axis.cross(u)
    return axis,u,v

def cloth(g,a,b,k,profile,m,hi,oval=1.04):
    # A twisted sleeve with separately placed folds, a broken silhouette
    # and less thickness across the wrist. Rings are oriented along the joint.
    n=16 if hi else 8
    axis,u,v=tube_axes(a,b,k)
    rings=[]
    for j,(t,r,tension) in enumerate(profile):
        center=a.lerp(b,t)
        row=[]
        for i in range(n):
            angle=TAU*i/n
            wave=sin(3*angle-.63*j+k)*.37+sin(5*angle+.43*j)*.23+sin(2*angle+.78*j)*.4
            fold=tension*(.007*sin(angle*2+1.2*j)+.009*sin(angle+.43*j))
            radial=r*(1.+tension*.119*wave)
            row.append(tuple(center+axis*fold+radial*(u*cos(angle)+v*(oval*sin(angle)))))
        rings.append(row)
    g.rings(rings,m,smooth=True)

def applique(g,a,b,k,t0,t1,r0,r1,angle,m,n=7):
    # A rectangular patch wrapped around the outer sleeve.
    axis,u,v=tube_axes(a,b,k)
    rows=[]
    for j in range(n):
        theta=-angle+2*angle*j/(n-1)
        direction=u*cos(theta)+v*sin(theta)
        top=a.lerp(b,t0)+direction*r0
        low=a.lerp(b,t1)+direction*r1
        rows.append([tuple(x) for x in (top,low,low+direction*.004,top+direction*.004)])
    # The outward normal of the front face points along the sleeve radius.
    g.rings(rows,m,smooth=True)

def upper(g,a,elbow,k,team,hi):
    profile=[(-.25,.035,.1),(-.2,.071,.14),(-.1,.091,.31),(.04,.102,.49),
        (.14,.102,.44),(.2,.097,.58),(.31,.089,.64),(.39,.091,.54),(.45,.086,.6),
        (.53,.081,.48),(.55,.086,.81),(.59,.079,.66),(.67,.08,.5),
        (.72,.076,.75),(.78,.081,.62),(.81,.074,.75),(.89,.078,.46),(.95,.069,.27),(1.06,.052,.06)]
    cloth(g,a,elbow,k,profile if hi else [profile[i]for i in (0,2,4,8,14,18)],"ripstop",hi)
    cloth(g,a,elbow,k,[(.402,.093,.1),(.426,.095,.11),(.53,.09,.1),(.54,.087,.1)],"paintstripe",hi)
    if hi:
        applique(g,a,elbow,k,.063,.408,.11,.098,.706,"carrier")
        applique(g,a,elbow,k,.1,.371,.114,.103,.59,"loop")
        applique(g,a,elbow,k,.14,.34,.117,.112,.44,"idcloth")
        applique(g,a,elbow,k,.168,.217,.121,.12,.327,"stencil",5)
        applique(g,a,elbow,k,.245,.302,.118,.117,.207,"paintstripe",5)
        cloth(g,a,elbow,k,[(.422,.096,0),(.444,.095,0)],"accent",True)
        axis,u,v=tube_axes(a,elbow,k)
        for sign in [-1,1]:
            piping(g,[a.lerp(elbow,f)+(u*.72+v*(sign*.73))*r for f,r in
                      [(.01,.105),(.21,.104),(.4,.096),(.56,.086),(.71,.078)]],.003,"loop",5)

def forearm(g,elbow,c,k,hi):
    n=14 if hi else 7
    g.sphere(elbow,(.076,.076,.074),"textile",n,7 if hi else 4)
    profile=[(-.08,.062,.3),(-.015,.074,.42),(.083,.077,.86),(.135,.069,.55),
             (.18,.079,.75),(.24,.07,.55),(.31,.073,.75),(.34,.069,.64),
             (.4,.068,.61),(.46,.062,.74),(.5,.066,.86),(.55,.062,.65),
             (.597,.063,.75),(.645,.058,.76),(.67,.059,.56),(.73,.053,.53),
             (.795,.053,.23),(.86,.045,.1),(.945,.042,0)]
    cloth(g,elbow,c,k,profile if hi else [profile[i] for i in (0,2,6,11,15,18)],"ripstop",hi)
    # Abrasion panel over the outer elbow and reinforced cuff.
    applique(g,elbow,c,k,-.058,.225,.078,.081,.91,"carrier",8 if hi else 4)
    if hi:
        applique(g,elbow,c,k,-.011,.184,.083,.085,.685,"graphite")
        for j in range(3):
            applique(g,elbow,c,k,.026+.049*j,.046+.049*j,.087,.087,.492,"binding",4)
    cloth(g,elbow,c,k,[(.707,.057,.1),(.722,.061,0),(.799,.058,0),(.81,.053,.1)],"webbing",hi)
    cloth(g,elbow,c,k,[(.808,.053,0),(.837,.054,0),(.944,.048,0),(.969,.04,0)],"knit",hi)
    if hi:
        # Field instrument, perched on a rigid buckle above the cuff.
        axis,u,v=tube_axes(elbow,c,k)
        wrist=elbow.lerp(c,.757)
        if k<0:
            from mathutils import Matrix
            z=(u-Z*.09).normalized()
            x=axis
            y=z.cross(x).normalized()
            z=x.cross(y)
            rot=Matrix((x,y,z)).transposed()
            for dist,width,height,d,m in [(.057,.07,.072,.023,"graphite"),(.069,.059,.064,.008,"binding"),
                                           (.075,.046,.047,.005,"oleophobic")]:
                g.box(wrist+z*dist,(width,height,d),m,rot,.005)
            for j,r in enumerate([.036,.022,.029]):
                g.box(wrist+z*.078+x*.009*(j-1),( .004,r,.001),"accent" if j==0 else "seam",rot)
        else:
            applique(g,elbow,c,k,.728,.783,.062,.061,.51,"binding")
def glove(g,c,k,hi):
    # Palm centre is the IK contact. Model finger arcs at the grip rather
    # than reshaping the skeleton used by the weapon and recoil animations.
    n=14 if hi else 7
    g.sphere(c,(.047,.057,.047),"knit",n,8 if hi else 4,(.12,0,0))
    if not hi:return
    if k<0:
        # Cupped support hand. Knuckles run along the handguard.
        g.sphere(c+Vector((-.025,-.003,-.004)),(.023,.049,.042),"graphite",12,7)
        for j in range(4):
            y=.041-j*.024
            tip=.034-.006*abs(j-1)
            path=[(-.023,y,-.008),(-.018,y,-.028),(.018,y,-.035),
                  (.054,y,-.027),(.074,y,-.003),(.077,y,tip)]
            piping(g,[c+Vector(p)for p in path],[.015,.015,.014,.013,.012,.009],"knit",8)
            g.sphere(c+Vector((-.035,y,-.009)),(.016,.013,.021),"rubber",9,5,(.07,-.32,0))
            g.tube(c+Vector((.014,y,-.036)),c+Vector((.033,y,-.033)),.0146,"palm",8,.013)
        piping(g,[c+Vector(p)for p in [(-.013,-.039,.009),(-.022,-.027,.027),
               (-.018,-.005,.058),(-.015,.02,.067),(-.011,.031,.065)]],
               [.021,.02,.019,.016,.012],"palm",9)
        g.sphere(c+Vector((-.046,-.009,.006)),(.006,.029,.022),"webbing",10,5,(0,.17,0))
    else:
        for j in range(4):
            z=.04-j*.022
            path=[(.021,.002,z),(.019,.029,z),(.007,.045,z),
                  (-.023,.047,z-.003),(-.046,.035,z-.004)]
            if not j:path[-2:]=[(.001,.072,z+.007),(-.016,.075,z+.008)]
            piping(g,[c+Vector(p)for p in path],[.015,.015,.014,.012,.011],"knit",8)
            g.sphere(c+Vector((.031,.025,z-.002)),(.013,.022,.012),"rubber",8,5)
        piping(g,[c+Vector(p)for p in [(.01,-.026,.01),(-.017,-.028,.028),
               (-.048,-.013,.033),(-.055,.018,.025)]],[.024,.02,.018,.013],"palm",9)

def thigh(g,a,b,k,hi):
    profile=[(-.119,.074,.25),(-.05,.095,.34),(.055,.109,.41),(.16,.113,.42),
             (.244,.105,.57),(.37,.107,.66),(.42,.099,.61),(.489,.093,.41),
             (.589,.095,.41),(.656,.086,.52),(.71,.091,.79),(.77,.081,.81),
             (.83,.088,.72),(.86,.08,.56),(.93,.087,.72),(1.052,.069,.33)]
    cloth(g,a,b,k,profile if hi else [profile[i] for i in (0,2,4,9,13,15)],"textile",hi,1.13)
    cloth(g,a,b,k,[(.39,.104,.13),(.435,.105,.12),(.512,.101,.08),(.522,.096,.07)],"loop",hi,1.16)
    # Hanging cargo pouch and pull tabs.
    x=k*.222
    if k>0:
        g.box((x,.017,.687),(.059,.146,.196),"binding",(-.12,0,0),.016 if hi else 0)
        g.box((x+k*.019,.02,.658),(.059,.122,.154),"carrier",(-.12,0,0),.017 if hi else 0)
        if hi:
            g.box((x+k*.047,.018,.683),(.018,.032,.133),"webbing",b=.006)
            for j in range(3):
                g.box((x+k*.057,.039,.675-.018*j),(.012,.062,.006),"graphite",b=.001)
    else:
        loft(g,[(.58,x,.037,.029,.053),(.613,x,.037,.04,.074),(.692,x,.028,.048,.081),
                (.747,x,.021,.039,.071)],"ripstop",12 if hi else 7,.51,.024)
        g.box((x+k*.027,.019,.733),(.047,.156,.061),"webbing",(.1,0,0),.009 if hi else 0)
        if hi:
            for j in [-1,1]:
                g.box((x+k*.046,.021+.041*j,.689),(.016,.029,.097),"loop",b=.003)
                g.box((x+k*.057,.021+.041*j,.685),(.008,.033,.026),"graphite",b=.003)
    if hi:
        # Seams follow the side of the moving leg.
        piping(g,[a.lerp(b,t)+Vector((k*r*.61,r*.89,0)) for t,r in
                  [(.1,.112),(.32,.111),(.514,.104),(.67,.094),(.78,.091)]],.002,"loop",5)

def shin(g,knee,ankle,k,hi):
    profile=[(-.137,.049,0),(-.091,.079,.18),(-.016,.084,.28),(.079,.08,.3),
             (.143,.074,.44),(.23,.078,.49),(.29,.081,.63),(.38,.08,.71),
             (.439,.078,.72),(.502,.074,.65),(.56,.077,.72),(.59,.07,.75),
             (.635,.074,.81),(.69,.069,.7),(.728,.076,.54),(.83,.062,.12),(.94,.061,.1)]
    cloth(g,knee,ankle,k,profile if hi else [profile[i] for i in (0,2,4,6,10,15,16)],"textile",hi,1.05)
    x=k*.141
    cloth(g,knee,ankle,k,[(.09,.086,.11),(.18,.084,.11)],"loop",hi)
    loft(g,[(.398,x,.1,.046,.027),(.425,x,.108,.069,.04),
            (.489,x,.115,.077,.05),(.55,x,.111,.071,.043),(.576,x,.094,.056,.034)],
         "carrier",12 if hi else 7,.58)
    if hi:
        loft(g,[(.421,x,.135,.043,.016),(.449,x,.143,.055,.028),(.501,x,.152,.061,.026),
                 (.531,x,.141,.054,.024),(.55,x,.134,.039,.016)],"graphite",12,.61)
        for j in [-1,0,1]:
            g.box((x,.179-abs(j)*.006,.493+j*.024),(.086-abs(j)*.016,.007,.007),"binding",b=.002)
        for u in [-1,1]:
            g.tube((x+u*.057,.141,.534),(x+u*.057,.15,.534),.005,"titanium",7)
        cloth(g,knee,ankle,k,[(.716,.078,.18),(.782,.077,.21)],"webbing",True)

def boot(g,k,hi):
    # A shaped heel, raised toe clearance, toe cap, tread and crossed laces.
    x=k*.15
    n=16 if hi else 8
    loft(g,[(.011,x,.056,.076,.144),(.03,x,.056,.081,.153),
            (.055,x,.056,.08,.15),(.065,x,.056,.075,.145)],"binding",n,.58)
    loft(g,[(.046,x,.053,.073,.145),(.071,x,.052,.077,.143),
            (.093,x,.051,.071,.135),(.113,x,.034,.069,.116),
            (.139,x,.012,.068,.093),(.18,x,.004,.07,.081),
            (.207,x,.002,.075,.079),(.228,x,-.002,.073,.073)],"knit",n,.7)
    if not hi:return
    loft(g,[(.045,x,.145,.068,.062),(.076,x,.143,.073,.063),(.1,x,.133,.063,.051),
            (.106,x,.121,.059,.029)],"graphite",14,.71)
    loft(g,[(.172,x,.003,.072,.081),(.201,x,.001,.076,.081),
            (.214,x,-.001,.073,.079)],"graphite",14,.78)
    for j in range(8):
        g.box((x,-.066+j*.035,.013),(.144 if j<7 else .128,.019,.025),"rubber",b=.003)
    for j in range(4):
        y=.115-.011*j
        z=.113+.019*j
        for s in [-1,1]:
            a=Vector((x+s*.041,y,z))
            g.tube(a,a+Vector((-s*.081,-.012,.017)),.0037,"webbing",5)
            g.tube(a-Y*.009,a+Y*.005,.006,"titanium",6)
    g.box((x,-.078,.202),(.027,.021,.067),"webbing",(.22,0,0),.006)
