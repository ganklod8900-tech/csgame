"""Original C-division equipment built at metre scale. Grip at origin, sight along local Y."""
from kit import *

names=['rift','aster','kestrel','flux','quarry','fin','mist','pulse']
full=['RIFT  /  27','ASTER  /  9','KESTREL  /  1','FLUX  /  4','QUARRY  /  6','FIN  /  8','MIST  /  2','PULSE  /  3']
def colors():
    mat('rubber','161c22',.71,.03,5)
    mat('carbon','2a333c',.45,.28,2)
    mat('receiver','3a4650',.38,.68,2)
    mat('nickel','838f95',.33,.8,2)
    mat('port','090e14',.4,.4)
    mat('ceramic','dbd9c8',.34,.18,2)
    mat('enamel','137881',.37,.48,2)
    mat('navy','243b52',.57,.22,2)
    mat('copper','ed6329',.34,.48,2)
    mat('safety','fcb834',.38,.26,2)
    mat('led','7dffeb',.24,.1,0,3.6)
    mat('lens','329fab',.15,.74,0,0,.32)
    mat('knit','20282e',.82,.02,5)
    mat('palm','46484b',.86,0,5)
    mat('band','b69e79',.79,.07,5)
    mat('strap','647368',.79,.03,5)
    mat('blade','c4d2d1',.23,.82,2)
def barrel(g,start,end,r,color,detail):
    g.tube((0,start,0),(0,end,0),r,color,20 if detail else 8,bevel=.0012 if detail else 0)
def screw(g,k,x,y,z):
    g.tube((k*x,y,z),(k*(x+.002),y,z),.005,'nickel',10)
    g.tube((k*(x+.002),y,z),(k*(x+.00225),y,z),.0026,'port',6,smooth=False)
def firearm(idx,body,slide,mag,hi):
    b=body.box;t=body.tube
    pistol=idx==1;smg=idx==3;sniper=idx==2;shotgun=idx==4
    length=[.603,.184,.812,.427,.715][idx]
    end=[.454,.135,.524,.332,.445][idx]
    paint=['ceramic','enamel','navy','safety','copper'][idx]
    bevel=.005 if hi else 0
    # Grip, undercut and protected trigger.
    body.prism([(-.018,-.023),(.032,-.026),(.003,-.171),(-.059,-.164),(-.05,-.135)],.048,'rubber')
    b((0,-.027,-.162),(.054,.068,.021),'carbon',(.16,0,0),bevel)
    b((0,.046,-.084),(.027,.083,.009),'receiver',b=.002)
    b((0,.084,-.065),(.029,.01,.049),'receiver',(-.34,0,0),.002)
    b((0,.041,-.062),(.014,.012,.036),'copper',(.37,0,0),.003)
    if hi:
        for i in range(8):b((0,-.012-i*.0029,-.079-i*.0086),(.05,.049,.0039),'palm',(.17,0,0),.001)
    if pistol:
        b((0,.053,-.034),(.055,.207,.034),'carbon',b=.007)
        slide.box((0,.055,.005),(.056,.23,.058),paint,b=.005)
        for i in range(8):
            slide.box((0,-.048+i*.007,.006),(.058,.004,.046),'receiver',(-.32,0,0),.001)
        # Open rear notch, contrasting inserts, matte back plate and stepped rails.
        slide.box((0,-.035,.036),(.045,.023,.007),'carbon',b=.0012)
        for k in [-1,1]:
            slide.box((k*.016,-.035,.044),(.014,.021,.014),'carbon',b=.0012)
            if hi:
                slide.tube((k*.014,-.045,.046),(k*.014,-.046,.046),.0019,'led',12)
                slide.box((k*.021,.054,.033),(.003,.163,.003),'carbon',b=.00045)
                slide.box((k*.026,.077,.012),(.006,.076,.023),'receiver',b=.002)
                for j in range(4):
                    slide.box((k*.027,.108+j*.01,.009),(.004,.005,.035),'port',(.2,0,0),.0007)
                screw(body,k,.029,.044,-.031)
        slide.box((0,.154,.04),(.008,.016,.018),'carbon',b=.00065)
        slide.box((0,.146,.047),(.004,.002,.0038),'copper',b=.0006)
        if hi:
            slide.box((.009,.043,.032),(.034,.054,.006),'receiver',b=.002)
            slide.box((.01,.043,.035),(.022,.032,.003),'nickel',b=.001)
            slide.box((0,-.06,.006),(.038,.005,.042),'carbon',b=.002)
            for j in range(4):
                slide.box((0,-.0625,-.01+j*.004),(.028,.0015,.0016),'receiver',b=.00036)
            slide.tube((0,-.061,.014),(0,-.063,.014),.007,'port',20)
            slide.tube((0,-.063,.014),(0,-.064,.014),.004,'copper',18)
            for j in range(3):b((0,.117+j*.012,-.052),(.038,.007,.008),'receiver',b=.0014)
        barrel(body,.16,length,.018,'receiver',hi)
        mag.box((0,-.035,-.141),(.045,.056,.084),'nickel',(.21,0,0),.003)
        mag.box((0,-.045,-.183),(.054,.065,.015),'copper',(.21,0,0),.004)
        body.text('A9',(-.0285,.083,.006),.023,'ceramic',-pi/2)
        return length
    # Telescoping butt, two rails and cheek rest.
    for z in [-.041,.014]:t((0,-.266,z),(0,-.042,z),.016,'receiver',12)
    body.prism([(-.271,-.118),(-.231,-.067),(-.148,-.043),(-.116,-.008),(-.121,.031),(-.26,.034)],.056,'carbon')
    b((0,-.258,-.046),(.061,.038,.166),'rubber',(-.1,0,0),bevel)
    if hi:
        b((0,-.183,.023),(.063,.135,.034),paint,b=.006)
        for i in range(9):b((0,-.274-i*.001,.021-i*.017),(.064,.011,.006),'palm',b=.002)
        for k in [-1,1]:
            b((k*.028,-.205,-.031),(.008,.085,.026),'port',(.2,0,0),.004)
            b((k*.032,-.211,-.032),(.003,.057,.01),'receiver',(.2,0,0),.001)
            screw(body,k,.032,-.142,-.012)
    # Main shell with faceted bevels. Ejection port and external charging sled are separate.
    body.prism([(-.09,.022),(-.071,.055),(.149,.055),(.193,.026),(.183,-.064),(.094,-.07),(.071,-.033),(-.039,-.038),(-.086,-.01)],.073,'receiver')
    b((0,.047,.029),(.08,.253,.069),paint,b=bevel)
    b((0,.021,-.015),(.08,.216,.039),'carbon',b=bevel)
    b((0,.143,-.046),(.083,.109,.067),paint,(.1,0,0),bevel)
    b((0,.141,-.078),(.086,.116,.014),'carbon',(.1,0,0),bevel)
    b((0,-.081,.016),(.086,.034,.081),'carbon',b=bevel)
    b((0,-.092,.033),(.09,.024,.024),'enamel',b=bevel)
    if hi:
        for k in [-1,1]:
            b((k*.041,.034,.032),(.006,.13,.026),'port',b=.002)
            slide.box((k*.045,.055,.032),(.006,.074,.019),'nickel',b=.001)
            for j in range(5):slide.box((k*.049,.077-.009*j,.032),(.002,.004,.018),'carbon',(-.26,0,0))
            b((k*.041,-.022,-.012),(.008,.056,.017),'receiver',b=.003)
            b((k*.048,-.024,-.012),(.006,.03,.009),'copper',(-.25,0,0),.002)
            for y,z in [(-.06,.028),(-.037,.049),(.112,.035),(.161,.028),(.084,-.016),(.11,-.048),(.165,-.05)]:
                screw(body,k,.042,y,z)
            b((k*.041,-.003,.054),(.003,.074,.006),'enamel')
            body.text(full[idx],(k*.043,.137,-.029),.012,'carbon',k*pi/2)
            for i in range(4):b((k*.043,.132+i*.009,-.056),(.002,.005,.016),'enamel',(.36,0,0))
        slide.box((-.056,.019,.032),(.038,.022,.017),'carbon',b=.003)
        slide.box((-.073,.019,.032),(.014,.027,.018),'copper',b=.003)
    # Floating handguard.
    barrel(body,.129,length,.018,'receiver',hi)
    barrel(body,.175,end,.037,'carbon',hi)
    b((0,(.184+end)*.5,.007),(.074,end-.184,.095),paint,b=bevel)
    b((0,(.165+end)*.5,-.035),(.077,end-.158,.029),'carbon',b=bevel)
    if hi:
        for i in range(round((end-.18)/.028)):
            for k in [-1,1]:
                for z in [.026,-.013]:
                    b((k*.037,.202+i*.027,z),(.007,.014,.021),'port',(-.36,0,0),.002)
                b((k*.039,.2+i*.027,.005),(.006,.022,.005),'nickel')
        for j in range(2):
            b((0,end-.045+j*.025,.007),(.08,.013,.096),'enamel' if j==0 else 'carbon',b=.005)
    # Upper rail, gas shroud and compensator crown.
    b((0,(end-.068)*.5,.057),(.044,end+.072,.016),'receiver',b=.002)
    if hi:
        for i in range(round((end+.058)/.016)):b((0,-.063+.016*i,.067),(.055,.009,.009),'carbon',b=.0018)
    barrel(body,end-.006,end+.024,.035,'carbon',hi)
    barrel(body,end+.024,end+.037,.028,'copper',hi)
    m_len=.136 if sniper else .071
    barrel(body,length-m_len,length,.031 if sniper else .026,'carbon',hi)
    barrel(body,length-.002,length+.001,.014,'port',hi)
    if hi:
        for j in range(4):barrel(body,length-.018-j*.012,length-.013-j*.012,.028,'receiver',hi)
    if shotgun:
        t((0,.115,-.058),(0,.672,-.058),.02,'carbon',16)
        mag.box((0,.339,-.066),(.082,.219,.052),'rubber',b=.013)
        for i in range(11):mag.box((0,.243+.018*i,-.065),(.087,.01,.054),'receiver',b=.004)
    else:
        # Reloadable detachable magazine, origin on release lug.
        dep=.154 if not smg else .219; w=.055 if not smg else .043
        mag.prism([(.101,-.061),(.179,-.061),(.192,-dep),(.216,-dep-.074),(.144,-dep-.092),(.115,-dep)],w,'carbon')
        mag.box((0,.18,-dep-.083),(w+.011,.084,.021),'enamel',(.24,0,0),.004)
        if hi:
            for k in [-1,1]:
                for j in range(3):mag.box((k*w*.5,.126+.018*j,-.13),(.007,.01,.085),'receiver',(.173,0,0),.002)
                mag.box((k*w*.5,.162,-dep-.022),(.008,.06,.021),'safety',(.24,0,0),.002)
    if sniper:
        for y in [-.008,.118]:b((0,y,.104),(.051,.034,.089),'carbon',b=.004)
        for start,stop,r,col in [(-.115,.235,.033,'receiver'),(-.123,-.069,.046,'carbon'),(-.115,-.109,.047,'copper'),(.16,.249,.058,'carbon'),(-.124,-.123,.038,'lens')]:
            t((0,start,.145),(0,stop,.145),r,col,28)
        t((0,.058,.145),(0,.058,.204),.026,'carbon',20)
        t((-.066,.058,.145),(.066,.058,.145),.023,'receiver',20)
    elif not shotgun:
        # Aperture, sight mount and illuminated reticle.
        b((0,.046,.077),(.067,.088,.02),'carbon',b=.004)
        for k in [-1,1]:
            b((k*.032,.054,.111),(.011,.059,.067),'receiver',b=.004)
            b((k*.0275,.054,.145),(.012,.059,.022),'receiver',(0,-k*.54,0),.003)
        b((0,.054,.153),(.051,.059,.011),'receiver',b=.003)
        b((0,.038,.117),(.054,.001,.058),'lens')
        b((0,.032,.116),(.002,.001,.002),'led')
        b((0,-.002,.079),(.038,.009,.011),'rubber',b=.001)
        for i in range(3):b((.01*(i-1),-.007,.079),(.006,.002,.004),'led')
        if hi:
            for x in [-.019,.019]:t((x,.023,.153),(x,.026,.153),.003,'nickel',9)
            b((-.042,.049,.104),(.015,.035,.026),'carbon',b=.003)
            b((-.051,.05,.105),(.004,.015,.008),'copper',b=.001)
    else:
        b((0,end-.02,.08),(.008,.016,.016),'led')
    return length

def melee(g,idx,move,hi):
    b,t=g.box,g.tube
    if not hi:
        if idx==5:
            t((0,-.094,0),(0,.034,0),.023,'rubber',7)
            b((0,.042,0),(.025,.017,.106),'receiver')
            g.prism([(.049,-.019),(.168,-.017),(.241,.031),(.164,.026),(.051,.023)],.009,'blade')
            move.torus((0,-.106,0),.018,.0035,'nickel',(0,pi/2,0),7,3)
            return .248
        tone='enamel' if idx==6 else 'copper'
        t((0,0,-.102),(0,0,.029),.052,'carbon',8)
        for z in [-.101,.012]:
            t((0,0,z),(0,0,z+.019),.053,tone,8)
        t((0,0,.028),(0,0,.053),.031,'nickel',7)
        move.box((0,-.038,.034),(.028,.015,.081),'carbon',(-.36,0,0))
        return .064
    if idx==5:
        t((0,-.094,0),(0,.034,0),.022,'rubber',14)
        for j in range(8):t((0,-.09+.014*j,0),(0,-.084+.014*j,0),.024,'carbon',14)
        b((0,.042,0),(.025,.017,.106),'receiver',b=.005)
        t((0,.031,0),(0,.041,0),.026,'copper')
        g.prism([(.049,-.019),(.168,-.017),(.241,.031),(.164,.026),(.085,.02),(.078,.026),(.051,.023)],.009,'blade')
        g.prism([(.049,-.004),(.168,-.003),(.224,.026),(.14,.02),(.056,.018)],.011,'receiver')
        for k in [-1,1]:
            for i in range(5):b((k*.006,.073+i*.013,.007),(.002,.008,.01),'copper',(.3,0,0))
        move.torus((0,-.106,0),.018,.0035,'nickel',(0,pi/2,0))
        return .248
    col='enamel' if idx==6 else 'copper'
    t((0,0,-.106),(0,0,.03),.048,'receiver',24,bevel=.009)
    for j in range(5):
        r=.051 if idx==6 else .05+.009*sin(j*pi/4)
        t((0,0,-.093+j*.023),(0,0,-.073+j*.023),r,col if j in [0,4] else 'carbon',18,bevel=.003)
    for j in range(12):
        a=j*pi/6
        b((.05*cos(a),.05*sin(a),-.033),(.007,.008,.068),'nickel' if idx==6 else 'rubber',(0,0,a),.002)
    t((0,0,.028),(0,0,.053),.031,'nickel')
    b((0,0,.056),(.032,.058,.02),'rubber',b=.005)
    move.torus((.037,.004,.053),.024,.0034,'safety',(0,pi/2,0),24)
    move.box((0,-.038,.034),(.028,.015,.081),'carbon',(-.36,0,0),.004)
    return .064
def grip_center(k,idx):
    if k<0:
        if idx==1:return Vector((-.042,.024,-.089))
        return Vector((-.042,.29,-.061 if idx!=4 else -.102))
    return Vector((.029,-.015,-.105 if idx<5 else -.044))

def hand(parent,k,idx):
    """Segmented padded gloves with separate articulated support grip."""
    g=Mesh('Arm.L' if k<0 else 'Arm.R')
    t,b,s=g.tube,g.box,g.sphere
    weapon=idx<5
    center=grip_center(k,idx)
    wrist=center+Vector((.016*k,-.056,-.031))
    elbow=Vector((-.38,-.115,-.29)) if k<0 else Vector((.23,-.38,-.27))
    d=(wrist-elbow).normalized()
    cuff=wrist-d*.09
    t(elbow,cuff,.078,'navy',16,.052)
    for j in range(7):
        q=.1+j*.12
        r=.081-.026*q
        c=elbow.lerp(cuff,q)
        n=(d+Vector((.12*k,.03,.084*(-1)**j))).normalized()
        t(c-n*.021,c+n*.023,r,'navy' if j!=5 else 'strap',16,r-.008,bevel=.004)
    for a1,a2,r,col in [(-.029,.01,.061,'rubber'),(.006,.026,.058,'strap'),(.026,.037,.058,'copper'),(.036,.092,.051,'knit')]:
        t(cuff+a1*d,cuff+a2*d,r,col,18,r-.004,bevel=.003)
    if k==-1:
        b(wrist-d*.061+Vector((-.017,0,.041)),(.08,.066,.02),'carbon',(.27,-.22,-.43),.008)
        b(wrist-d*.061+Vector((-.021,0,.05)),(.052,.041,.008),'enamel',(.27,-.22,-.43),.004)
    groups=[range(len(g.verts))]
    s(center,(.045,.061,.056),'knit',16,10,(.44,0,0))
    s(center+Vector((k*.026,-.007,0)),(.028,.052,.044),'palm',14,9,(.36,0,0))
    groups.append(range(groups[0].stop,len(g.verts)))
    for j in range(4):
        begin=len(g.verts)
        if k>0 or idx==1:
            p=center+Vector((k*.011,.026,.038-.021*j))
            a=p+Vector((-k*.023,.025,-.002));q=a+Vector((-k*.039,-.002,.005))
            if j==0 and k>0 and weapon:
                a=p+Vector((.001,.033,.003));q=a+Vector((-.018,.024,.002))
        else:
            p=center+Vector((.001,-.019+j*.019,-.025))
            a=p+Vector((.044,.004,-.015));q=a+Vector((.046,0,.023))
        r=.0128-j*.0008
        s(p,(.016,.015,.015),'palm',9,6)
        for u,v in [(p,a),(a,q)]:
            if u==a:mid=len(g.verts)
            t(u,v,r,'knit',10,r*.93)
            s(v,(r,r,r),'rubber',9,6)
        groups.append((p,a,q,range(begin,mid),range(mid,len(g.verts))))
    begin=len(g.verts)
    p=center+Vector((k*.012,-.022,.028));a=p+Vector((0,.027,.041));q=a+Vector((-k*.018,.043,.01))
    for u,v in [(p,a),(a,q)]:
        if u==a:mid=len(g.verts)
        t(u,v,.019,'palm',12,.015)
        s(v,(.015,.018,.015),'knit',10,6)
    groups.append((p,a,q,range(begin,mid),range(mid,len(g.verts))))
    from glove import bind
    return bind(parent,g,k,elbow,wrist,center,groups,weapon)
def animate(root,slide,mag,left,idx,fp=True):
    zero=(0,0,0);rest=(0,zero,zero)
    def end(t):return (t,zero,zero)
    draw=[(0,(.012,-.082,-.22),(-21,31,5)),(.24,(-.006,.01,.014),(2,-6,-2)),end(.37)]
    switch=[(0,(.0,-.12,-.32),(-26,21,-14)),(.19,(0,.03,.031),(3,6,1)),end(.3)]
    reload=[rest,(.25,(.034,.013,.015),(19,33,-7)),(.59,(.028,.015,.009),(12,39,-7)),(.95,(.026,.023,.024),(15,39,-8)),(1.17,(.022,.04,.032),(19,29,-6)),(1.38,(.008,.015,.002),(9,4,2)),end(1.55)]
    fire=[rest,(.034,(0,-.034,.012),(4.2,-1.9,0)),(.1,(.002,-.011,.006),(1.2,1.4,.23)),end(.2)]
    if idx==5:fire=[rest,(.1,(.08,-.08,.036),(12,23,-31)),(.21,(-.34,.26,-.065),(-23,67,33)),end(.5)]
    if idx>=6:fire=[rest,(.1,(.029,-.22,.02),(26,18,-43)),(.22,(-.07,.43,.16),(36,32,0)),(.35,(0,.23,-.6),(-33,0,0)),end(.6)]
    clips={'Idle':[rest,(.97,(.0017,.001,.003),(.24,.22,0)),end(2.)],'Draw':draw,
       'Holster':[(round(.37-t,2),p,r) for t,p,r in reversed(draw)],'Fire':fire,
       'Reload':reload,'Empty Reload':reload[:-2]+[(1.5,(.012,.013,.006),(4,-14,-5)),(1.75,(0,-.024,.006),(3,-4,1)),end(1.94)],
       'Inspect':[rest,(.4,(-.085,.095,.019),(9,34,39)),(1.25,(-.098,.063,.052),(15,53,46)),(1.74,(-.101,.05,.037),(8,-29,-19)),end(2.34)],'Equip':draw,'Switch':switch}
    for name,dur,amount in [('Walk',.74,.009),('Run',.52,.02)]:
        clips[name]=[(dur*i/8,(amount*sin(i*pi/4),-amount*.7*abs(sin(i*pi/4)),amount*.67*sin(i*pi/2)),(amount*40*sin(i*pi/2),31*amount*sin(i*pi/4),0)) for i in range(9)]
    if fp:actions(root,clips)
    if slide:actions(slide,{'Fire':[rest,(.034,(0,-.062,0),zero),end(.13)],
      'Empty Reload':[rest,end(1.46),(1.64,(0,-.073,0),zero),end(1.76),end(1.94)]})
    if mag:
        magseq=[rest,end(.29),(.55,(-.04,-.01,-.31),(11,7,7)),(.78,(-.08,-.04,-.49),(-8,9,12)),(1.,(-.006,0,-.078),zero),end(1.14)]
        if idx==4:magseq=[rest,(.35,(0,-.09,0),zero),end(.64),(.9,(0,-.09,0),zero),end(1.23)]
        actions(mag,{'Reload':magseq+[end(1.55)],'Empty Reload':magseq+[end(1.94)]})
    if left:
        seq=[rest,(.29,(.006,-.155,-.063),zero),(.58,(-.04,-.15,-.32),(9,6,4)),(.79,(-.08,-.155,-.49),(0,2,6)),(1.12,(0,-.155,-.084),zero)]
        actions(left,{'Reload':seq+[end(1.54)],'Empty Reload':seq+[(1.48,(-.054,-.25,.081),(12,-8,-6)),(1.69,(-.054,-.32,.081),zero),end(1.94)]})
def build(idx,fp=True,hi=True):
    reset();colors()
    root=empty('Grip')
    body=Mesh('Receiver');slide=Mesh('Bolt');mag=Mesh('Magazine')
    tip=firearm(idx,body,slide,mag,hi) if idx<5 else melee(body,idx,slide,hi)
    body.finish(root,uv=3.5)
    slide=slide.finish(root,pivot=(0,.03,.028),uv=4)
    mag=mag.finish(root,pivot=(0,.14,-.075),uv=4)
    empty('Socket.Muzzle',(0,tip,0),root)
    if idx<5:
        height=[.116,.053,.145,.116,.089][idx]
        empty('Socket.Optic',(0,.05,height),root)
        empty('Socket.Left',grip_center(-1,idx),root)
    empty('Socket.Right',grip_center(1,idx),root)
    if fp:
        hand(root,1,idx)
        left=hand(root,-1,idx) if idx<5 else None
        animate(root,slide,mag,left,idx)
    elif idx<5:
        animate(root,slide,mag,None,idx,False)
    name=names[idx]+('' if fp else '_world' if hi else '_lod')
    if hi:save('weapons/'+name)
    export('models/'+name,anim=fp or idx<5)
