"""Wind-shaped spruce silhouettes. Geometry only, no alpha cards."""
from math import pi, cos, sin
from random import Random

from kit import Vector, mat


def tree(g, x, y, height, rng):
    # Branchlets droop under snow. A raised spine and two secondary tips form
    # the top of a whorl. The darker underside remains visible from the yard.
    g.tube((x, y, -6.5), (x, y, height), .021*height, "cedar", 7, r2=.023)
    rot = rng.uniform(0, 2*pi)
    radius = height*rng.uniform(.132,.205)
    base = rng.uniform(.12,.32)
    lean = Vector((rng.uniform(-.39,.39),rng.uniform(-.3,.3),0.))
    for level in range(11):
        f = level/11.
        core = Vector((x,y,height*(base+(1-base)*f))) + lean*f*f
        length = radius*((1.-f)**.84)
        rot += rng.uniform(.51,1.31)
        need = rng.choice(["fir","fir","pine","spruce"])
        count = 8 if level<6 else 6
        for j in range(count):
            a = rot + (j+rng.uniform(-.15,.15))*2*pi/count
            u = Vector((cos(a),sin(a),0.))
            v = Vector((-sin(a),cos(a),0.))
            up = Vector((0.,0.,1.))
            l = length*rng.uniform(.73,1.19)
            stem = core + up*rng.uniform(-.024,.024)*height
            wide = l*rng.uniform(.18,.33)
            middle = stem + .49*l*u - up*(l*.155+.015*height)
            tip = stem + l*u - up*(l*rng.uniform(.27,.51)+.021*height)
            a1 = middle + wide*v
            b1 = middle - wide*v
            ridge = middle+up*(.124*l+.016*height)
            tail = tip-up*.147*l
            vtx = [stem+up*.064*height,a1,tip,b1,ridge,tail,stem-up*.036*height]
            white = rng.choice(["snow","drift","frost","icecap"]) if rng.random()>.19 else "needles"
            g.add(vtx,[(0,3,4),(0,4,1),(4,3,2),(1,4,2),
                       (1,2,5),(5,2,3),(6,1,5),(6,5,3)],
                  [white]*4+[need]*4)
            if level<6:
                for k,wing in [(-1,b1),(1,a1)]:
                    edge = middle+u*(.312*l)+v*k*wide*1.36-up*l*.27
                    pts = [ridge,wing,edge,tip,edge-up*l*.12]
                    triangles = [(0,1,2),(0,2,3),(1,4,2),(4,3,2)]
                    if k>0:
                        triangles = [tuple(reversed(face)) for face in triangles]
                    g.add(pts,triangles,[white,white,need,need])
    g.tube(Vector((x,y,height*.91))+lean, Vector((x,y,height*1.04))+lean,
           radius*.125,"frost",6,r2=.012,smooth=False)


def belt(g):
    mat("fir","153637",.91,0,3)
    mat("pine","263f40",.91,0,3)
    mat("needles","769193",.94,0,3)
    rng = Random(589)
    # Keep trees outside the playable bounds and the sweep of the two cable cars.
    for i in range(72):
        a = (i+rng.random())*2*pi/72
        x, y = cos(a), sin(a)
        r = rng.uniform(33.8,46.7)/max(abs(x),abs(y))
        x *= r
        y *= r
        clearance = abs(y-(-32.6+(x-5.1)*13/61.))
        if x<12 and clearance<5.8:
            continue
        h = rng.uniform(4.75,14.8)
        tree(g,x,y,h,rng)
