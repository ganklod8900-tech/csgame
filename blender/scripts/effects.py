"""Reusable local-effect meshes. Impact decal normal +Z. Other parts along +Y."""
from kit import *
def build():
    reset()
    mat('chip','d9c9ae',.88)
    mat('cut','544b43',.75)
    mat('soot','110f0e',.87)
    mat('light','ffffff',.74)
    mat('brass','ce9d52',.27,.86,2)
    mat('hot','ffda84',.82)
    mat('white','ffffda',.82)
    mat('ceramic','aececc',.61,.27,2)
    mat('rim','374751',.38,.61,2)
    mat('oxide','a43c1c',.57,.39,2)
    mat('shell','1e6d80',.51,.57,2)
    for name in ['mark','spark','flare','shell','fragment','puff']:
        g=Mesh(name.title())
        if name=='mark':
            n=17
            outer=[1+random.uniform(-.26,.28) for i in range(n)]
            for i in range(n):
                j=(i+1)%n
                def pt(k,r,z):
                    a=2*pi*k/n
                    return (cos(a)*r*outer[k],sin(a)*r*outer[k],z)
                g.add([(0,0,.034),pt(i,.46,.03),pt(j,.46,.03)],[(0,1,2)],'soot')
                g.add([pt(i,.46,.03),pt(i,.72,.046),pt(j,.72,.046),pt(j,.46,.03)],[(0,1,2,3)],'cut')
                g.add([pt(i,.72,.046),pt(i,1.,0),pt(j,1.,0),pt(j,.72,.046)],[(0,1,2,3)],'chip' if i%4 else 'cut')
        elif name=='spark':
            g.tube((0,-.5,0),(0,.5,0),.5,'light',5,.025,smooth=False)
        elif name=='flare':
            g.tube((0,-.03,0),(0,.22,0),.046,'white',11,.002)
            for i in range(10):
                a=i*2.4;u=random.uniform(.036,.085)
                g.tube((0,.022,0),(cos(a)*u,random.uniform(.06,.182),sin(a)*u),.016,'hot',4,.001,smooth=False)
        elif name=='shell':
            g.tube((0,0,0),(0,.038,0),.0048,'brass',8)
            g.tube((0,0,0),(0,.003,0),.0056,'brass',8)
            g.tube((0,.037,0),(0,.0385,0),.0041,'cut',8)
        elif name=='fragment':
            g.prism([(-.43,.32),(-.62,-.12),(.02,-.41),(.5,-.12),(.18,.51)],.052,'shell')
            g.box((0,.009,.02),(.092,.037,.72),'rim')
            g.box((0,.145,-.12),(.06,.178,.06),'oxide')
        elif name=='puff':
            g.sphere((0,0,0),(1.,1.,1.),'light',7,4)
        ob=g.finish()
        bpy.ops.object.select_all(action='DESELECT')
        ob.select_set(True)
        export('models/fx/'+name,selection=True)
    save('props/effects')
