"""Tide operators. Deformable segmented suits with articulated joints.
Local +Y is forward; all outfits share bone names and socket coordinates.
"""
from kit import *
from arsenal import colors
from math import sqrt
teams=['sounder','cinder']
def costume(team):
    colors()
    mat('uniform','344d60' if team==0 else '604536',.78,0.,5)
    mat('panel','23516b' if team==0 else 'ac472b',.61,.15,5)
    mat('accent','26cbcb' if team==0 else 'f88732',.36,.27,2)
    mat('plate','152c41' if team==0 else '482b29',.45,.39,2)
    mat('eye','65dfef' if team==0 else 'ffbf61',.19,.62,0,.35)
    mat('fabric','597887' if team==0 else 'ac7c5e',.92,0,5)
    mat('logo','f3e6c9',.5,.12,2)

def make_armature():
    data=bpy.data.armatures.new('Tide Skeleton')
    rig=obj('Operator',data)
    bpy.context.view_layer.objects.active=rig
    rig.select_set(True);bpy.ops.object.mode_set(mode='EDIT')
    def bone(name,head,tail,parent=None):
        b=data.edit_bones.new(name);b.head=head;b.tail=tail
        if parent:b.parent=data.edit_bones[parent]
    bone('Root',(0,0,0),(0,0,.24))
    bone('Pelvis',(0,0,.855),(0,0,.991),'Root')
    bone('Spine',(0,0,.991),(0,.018,1.223),'Pelvis')
    bone('Chest',(0,.018,1.223),(0,.031,1.446),'Spine')
    bone('Neck',(0,.031,1.446),(0,.051,1.525),'Chest')
    bone('Head',(0,.051,1.525),(0,.059,1.754),'Neck')
    for k,side in [(1,'.R'),(-1,'.L')]:
        bone('Thigh'+side,(k*.103,0,.87),(k*.141,.041,.496),'Pelvis')
        bone('Calf'+side,(k*.141,.041,.496),(k*.15,-.006,.142),'Thigh'+side)
        bone('Foot'+side,(k*.15,-.006,.142),(k*.15,.159,.092),'Calf'+side)
        a,b,c=arm(k)
        bone('Upper'+side,a,b,'Chest');bone('Forearm'+side,b,c,'Upper'+side)
        bone('Hand'+side,c,(c[0],c[1]+.075,c[2]),'Forearm'+side)
    bone('Weapon',(.117,.289,1.341),(.117,.471,1.341),'Hand.R')
    bpy.ops.object.mode_set(mode='OBJECT')
    return rig
def arm(k):
    return [Vector(q) for q in [(k*.219,.021,1.372),(.315,.111,1.105) if k>0 else (-.204,.275,1.144),(.136,.282,1.257) if k>0 else (.084,.555,1.279)]]
def make_suit(rig,team,hi):
    g=Mesh('Sounder' if not team else 'Cinder')
    t,s,b=g.tube,g.sphere,g.box
    n=12 if hi else 7
    groups={};joins=[];idx=0
    def bind(name):
        nonlocal idx
        groups.setdefault(name,[]).extend(range(idx,len(g.verts)));idx=len(g.verts)
    def pad(c,d,m,rot=None,r=.012):b(c,d,m,rot,r if hi else 0)
    def section(c,d,m):s(c,d,m,n,7 if hi else 4)
    def torso(rows,m):
        g.rings([[(width*cos(i*2*pi/n),y+depth*sin(i*2*pi/n),z)for i in range(n)]for z,y,width,depth in rows],m,smooth=True)
    torso([(.756,-.019,.128,.083),(.827,0,.196,.133),(.905,0,.189,.132),(.985,0,.158,.105)],'uniform')
    torso([(.91,0,.19,.131),(.971,.005,.189,.135)],'rubber')
    pad((0,.138,.94),(.102,.026,.05),'nickel')
    for k in [-1,1]:
        pad((k*.189,-.018,.905),(.079,.152,.165),'plate')
        pad((k*.188,-.015,.96),(.084,.158,.056),'fabric')
    bind('Pelvis')
    torso([(.96,0,.16,.099),(1.03,.003,.177,.112),(1.159,.011,.202,.132),(1.25,.013,.221,.136)],'knit')
    for i in range(3):
        pad((0,.124+i*.007,1.01+i*.06),(.321+i*.017,.043,.062),'plate',(.10,0,0))
    bind('Spine')
    torso([(1.135,.011,.196,.126),(1.269,.026,.232,.14),(1.37,.018,.246,.121),(1.448,.03,.155,.091),(1.479,.041,.085,.067)],'panel')
    # Shaped ballistic carrier front, back and three gusseted equipment pockets.
    pad((0,.147,1.291),(.344,.065,.247),'plate',(.086,0,0),.028)
    pad((0,.179,1.319),(.299,.032,.118),'panel',(.084,0,0),.021)
    pad((0,.204,1.341),(.146,.012,.041),'accent',(.08,0,0),.005)
    pad((0,-.123,1.267),(.369,.077,.357),'plate')
    pad((0,-.192,1.259),(.303,.145,.314),'panel',(.12,0,0),.044)
    pad((0,-.259,1.22),(.263,.038,.164),'uniform',(.14,0,0))
    pad((0,-.277,1.245),(.146,.018,.03),'accent')
    if hi:
        g.text('S O N A R' if team==0 else 'C I N D E R',(0,-.293,1.194),.034,'logo')
        for j in range(4):
            pad((0,-.283,1.115+j*.021),(.209,.014,.008),'rubber',r=.003)
        for k in [-1,1]:
            t((.112*k,-.183,1.409),(.122*k,.127,1.427),.042,'uniform',10)
            t((k*.12,.144,1.387),(k*.11,.161,1.217),.028,'fabric',10)
            pad((k*.123,.177,1.366),(.052,.03,.042),'rubber',r=.006)
            pad((.105*k,-.264,1.289),(.033,.03,.193),'knit')
        t((-.144,-.172,1.35),(-.173,-.175,1.675),.007,'carbon',8)
        t((-.171,-.175,1.67),(-.173,-.175,1.699),.012,'accent',8)
    for j in [-1,0,1]:
        pad((.106*j,.166,1.131),(.103,.089,.173),'uniform',r=.015)
        pad((.106*j,.178,1.187),(.107,.095,.074),'fabric',r=.012)
        if hi:
            pad((.106*j,.228,1.158),(.035,.009,.063),'rubber',r=.003)
            pad((.106*j,.231,1.153),(.018,.008,.014),'nickel',r=.003)
    bind('Chest')
    t((0,.025,1.403),(0,.053,1.592),.079,'knit',n)
    g.torus((0,.041,1.465),.104,.034,'fabric',n=n,k=6)
    bind('Neck')
    # Sealed marine helmet and mask. Visors face downrange, chin vents under them.
    section((0,.059,1.602),(.118,.114,.141),'knit')
    section((0,.026,1.69),(.145,.17,.123),'panel' if team==0 else 'plate')
    pad((0,.161,1.645),(.238,.067,.094),'rubber',r=.024)
    pad((0,.193,1.649),(.217,.032,.069),'eye',r=.015)
    pad((0,.194,1.581),(.136,.081,.103),'plate',(.17,0,0),.02)
    pad((0,.167,1.707),(.275,.124,.033),'accent' if team==1 else 'plate',(-.067,0,0))
    if team:pad((0,.063,1.78),(.101,.231,.038),'panel')
    if hi:
        pad((0,.213,1.667),(.173,.005,.006),'logo',r=.002)
        pad((0,.222,1.619),(.042,.027,.04),'carbon',r=.007)
        for j in range(4):pad((0,.24,1.557+j*.013),(.069,.009,.006),'nickel',r=.002)
        for k in [-1,1]:
            t((k*.097,.033,1.619),(k*.154,.033,1.619),.068,'carbon',14,bevel=.009)
            t((k*.154,.033,1.619),(k*.162,.033,1.619),.039,'accent',14)
            t((k*.046,.201,1.569),(k*.093,.217,1.57),.038,'receiver',10,bevel=.006)
            pad((k*.053,-.092,1.741),(.026,.105,.021),'accent',(.62,0,0),.006)
            for i in range(4):pad((k*.128,-.037+i*.033,1.731),(.02,.02,.018),'rubber',r=.004)
    bind('Head')
    for k,side in [(-1,'.L'),(1,'.R')]:
        hip=Vector((k*.103,0,.87));knee=Vector((k*.141,.041,.496));heel=Vector((k*.15,-.006,.142))
        t(hip,knee,.11,'uniform',n,.081)
        section(hip.lerp(knee,.23),(.113,.123,.127),'uniform')
        t(hip.lerp(knee,.44),hip.lerp(knee,.57),.102,'knit',n)
        pad((k*.211,.024,.678),(.071,.149,.156),'panel',(.12,0,0),.024)
        pad((k*.237,.024,.733),(.033,.152,.062),'fabric',(.17,0,0))
        bind('Thigh'+side)
        t(knee,heel,.08,'uniform',n,.064)
        section(knee,(.086,.09,.091),'knit')
        pad((.141*k,.11,.49),(.142,.091,.161),'plate',r=.027)
        if hi:
            pad((.141*k,.157,.479),(.094,.015,.086),'receiver',r=.007)
            for i in [-1,1]:pad((k*.141,.157,.489+.029*i),(.082,.019,.007),'knit',r=.002)
            t(knee.lerp(heel,.31),knee.lerp(heel,.39),.083,'fabric',n)
            t(knee.lerp(heel,.65),knee.lerp(heel,.8),.077,'knit',n)
        bind('Calf'+side)
        t((k*.15,0,.075),(k*.15,.001,.24),.082,'rubber',n,.074)
        pad((k*.15,.041,.073),(.155,.272,.132),'carbon',r=.033)
        pad((k*.15,.045,.03),(.163,.294,.06),'rubber',r=.021)
        if hi:
            pad((k*.15,.143,.078),(.151,.112,.082),'plate',r=.025)
            for i in range(4):pad((k*.15,.085-.008*i,.12+.017*i),(.098,.031,.011),'fabric',r=.003)
        bind('Foot'+side)
        a,m,c=arm(k)
        section(a,(.096,.102,.103),'uniform')
        t(a,m,.095,'uniform',n,.063)
        pad(a.lerp(m,.17),(.178,.176,.176),'panel',(.31,-k*.19,0),.034)
        t(a.lerp(m,.27),a.lerp(m,.38),.092,'accent',n,.087)
        if hi:t(a.lerp(m,.44),a.lerp(m,.51),.079,'plate',n)
        bind('Upper'+side)
        section(m,(.071,.084,.08),'knit')
        t(m,c,.073,'uniform',n,.046)
        t(m.lerp(c,.25),m.lerp(c,.75),.071,'plate',n,.058)
        t(m.lerp(c,.81),m.lerp(c,.91),.056,'fabric',n,.052)
        if hi:
            for i in range(4):t(m.lerp(c,.27+i*.088),m.lerp(c,.298+i*.088),.075-i*.0025,'receiver',n)
        bind('Forearm'+side)
        section(c,(.064,.073,.063),'rubber')
        if hi:
            for j in range(4):section(c+Vector((-.044,.039,.031-.021*j)),(.018,.031,.012),'knit')
        bind('Hand'+side)
    suit=g.finish(rig,uv=2.7)
    # The rigid plates are single-influence. A narrow transition on the
    # deformable undersuit shares weights around the joints.
    for name in groups:suit.vertex_groups.new(name=name)
    for name,ids in groups.items():
        group=suit.vertex_groups[name]
        group.add(ids,1.,'REPLACE')
        if name.startswith(('Calf','Forearm')):
            bone=rig.data.bones[name]
            near=[i for i in ids if (suit.data.vertices[i].co-bone.head_local).length<.085]
            if near:
                group.add(near,.74,'REPLACE')
                suit.vertex_groups[bone.parent.name].add(near,.26,'REPLACE')
    mod=suit.modifiers.new('Uniform skin','ARMATURE');mod.object=rig
    return suit

def animate(rig):
    ad=rig.animation_data_create()
    bones=rig.pose.bones
    for pb in bones:pb.rotation_mode='QUATERNION'
    def clip(name,duration,keys):
        act=bpy.data.actions.new('Operator.'+name);ad.action=act
        for step in range(keys):
            f=step/(keys-1)
            a=sin(2*pi*f);lift=abs(a);pulse=sin(f*pi)
            frame=1+round(f*30*duration)
            def pose(id,angles=(0,0,0),delta=(0,0,0)):
                bone=bones[id]
                basis=bone.bone.matrix_local.to_3x3()
                rotation=Euler(tuple(deg(v)for v in angles)).to_matrix()
                bone.rotation_quaternion=(basis.inverted()@rotation@basis).to_quaternion()
                bone.location=basis.inverted()@Vector(delta)
                bone.keyframe_insert(data_path='rotation_quaternion',frame=frame,group=id)
                bone.keyframe_insert(data_path='location',frame=frame,group=id)
            if name in ['Walk','Run','Strafe.L','Strafe.R']:
                run=name=='Run';stride=32 if run else 21
                lateral=(1 if name=='Strafe.R' else -1)if name.startswith('Strafe') else 0
                pose('Root',delta=(.016*a,0,(-.033 if run else -.021)*lift))
                pose('Spine',(-8 if run else -3,3*a,5*a))
                pose('Head',(5 if run else 2,-2*a,-4*a))
                for side,k in [('.L',-1),('.R',1)]:
                    swing=k*a;cycle=k*cos(2*pi*f)
                    bend=max(0.,cycle)*(48 if run else 32)
                    hip=swing*stride+bend*.61
                    pose('Thigh'+side,(hip if not lateral else bend*.51,-lateral*swing*21,0))
                    pose('Calf'+side,(-bend,0,0))
                    pose('Foot'+side,(-hip+bend if not lateral else bend*.49,lateral*swing*21,0))
                    pose('Upper'+side,(swing*4,0.,0.))
            elif name=='Idle':
                pose('Spine',(1.16*a,0,0))
                pose('Head',(-.78*a,0.,1.48*a))
            elif name=='Crouch':
                pose('Root',delta=(0,-.12,-.48+.009*a))
                pose('Spine',(-17,1.*a,0));pose('Head',(16,0,0))
                for side in ['.L','.R']:
                    pose('Thigh'+side,(69,0.,0.));pose('Calf'+side,(-137,0.,0.));pose('Foot'+side,(68,0.,0.))
            elif name=='Jump':
                pose('Spine',(-11*pulse,0,0))
                for side,v in [('.L',1.),('.R',.53)]:
                    pose('Thigh'+side,(53*v*pulse,0,0));pose('Calf'+side,(-76*v*pulse,0,0));pose('Foot'+side,(21*v*pulse,0.,0.))
            elif name=='Fire':
                pose('Chest',(5*pulse,0,0),(0,-.024*pulse,0));pose('Head',(-4*pulse,0,0))
            elif name=='Reload':
                pose('Chest',(-7*pulse,2*pulse,-13*pulse))
                pose('Forearm.L',(-44*pulse,21*pulse,16*pulse))
                pose('Upper.R',(22*pulse,0,2*pulse))
            elif name=='Switch':
                for side in ['.L','.R']:pose('Upper'+side,(-57*pulse,0,0))
            elif name=='Hurt':
                pose('Chest',(10*pulse,8*pulse,5*pulse));pose('Head',(6*pulse,4*pulse,0))
            elif name=='Death':
                q=min(f*1.26,1.);angle=q*q*86
                pose('Root',(angle,0,0),(.05*q,-.18*q,.145*q))
                pose('Chest',(3*q,-8*q,0))
                pose('Head',(-7*q,16*q,-34*q))
                for side,v in [('.L',1),('.R',-1)]:
                    pose('Upper'+side,(-46*q,-32*q*v,0));pose('Forearm'+side,(-27*q,0,0))
                    pose('Thigh'+side,(10*q,13*v*q,0));pose('Calf'+side,(-18*q,0,0))
        ad.action=None
        for pb in bones:pb.matrix_basis=Matrix.Identity(4)
        track=ad.nla_tracks.new();track.name=name;track.strips.new(name,1,act);track.mute=True
    for name,time,frames in [('Idle',1.8,9),('Walk',.83,13),('Run',.57,13),('Strafe.L',.75,13),('Strafe.R',.75,13),('Jump',.62,7),('Crouch',1.25,7),('Fire',.18,4),('Reload',1.55,9),('Switch',.36,5),('Hurt',.3,6),('Death',.91,12)]:
        clip(name,time,frames)
def build():
    for team,name in enumerate(teams):
        for hi in [True,False]:
            reset();costume(team)
            rig=make_armature()
            make_suit(rig,team,hi)
            animate(rig)
            key=name if hi else name+'_lod'
            save('characters/'+key)
            export('models/'+key,True)
