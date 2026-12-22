"""Fjell 12. A mountain telemetry station above a snow-filled cirque.

Negative X is the freight yard, positive X the summit office. The radar
platform to the north and the southern gondola terminus are linked by a
covered, offset transfer hall. Geometry in metres, +Y north, Z up.
"""
from math import pi

from kit import mat, reset
from stage import Stage


def colors():
    mat("snow","edf5f7",.96,0,1)
    mat("ice","b5c9d1",.72,.05,1)
    mat("gneiss","4f6273",.9,0,3)
    mat("slate","465868",.63,.12,2)
    mat("yard","9ca5a9",.89,.02,3)
    mat("zinco","718795",.38,.76,2)
    mat("ink","243544",.54,.42,2)
    mat("arctic","357594",.51,.16,2)
    mat("vermilion","c33f2d",.64,.18,2)
    mat("rescue","ffb127",.54,.17,2)
    mat("timber","b7825f",.86,0,4)
    mat("dusk","223449",.26,.43,0)
    mat("warm","ffefbb",.4,.0,0,2.4)
    mat("glacier","83f2ff",.29,.1,0,1.4)
    mat("pane","96c9db",.14,.26,0,0,.38)


# Envelope, height and cladding of each non-enterable wing.
WINGS=[
    (-16, .5, 5.6, 7.8, 5.1, "arctic"),
    (-11.3, 11.1, 11.4, 6.4, 5.85, "snow"),
    (-15, 16.2, 4, 3.8, 4.35, "vermilion"),
    (-22.7, 17.1, 3.6, 6.2, 3.95, "slate"),
    (-11.5, -10.8, 8.7, 7.4, 5.55, "snow"),
    (-7.7, -16.2, 4.6, 3.4, 3.8, "timber"),
    (-21.5, -18.8, 5.3, 6.7, 4.3, "arctic"),
    (17.1, 1., 5.6, 7.2, 5.6, "vermilion"),
    (11.6, 10.3, 9.6, 5.1, 5.2, "snow"),
    (19., 16.8, 4.6, 8., 4.8, "timber"),
    (11.85, -8.3, 10.4, 5.2, 5.55, "arctic"),
    (19.2, -18.8, 5.2, 6.2, 4.15, "snow"),
    (-.3, 2.2, 5.4, 4.4, 3.65, "slate"),
    (2.7, -5., 4.5, 3.2, 3.9, "snow"),
    (-8.7, 27., 6.6, 6., 4.2, "slate"),
    (5.1, -27.25, 8.2, 5.5, 5.8, "ink"),
]

# Pallets, luggage and sensor cases. x,y, footprint, height, base, cladding.
CARGO=[
    (-22, 7.8, 3.4, 1.9, 1.22, 0, "timber"),
    (-20.5, -7., 2.4, 2.8, 2.2, 0, "slate"),
    (-8.4, 3.5, 2.8, 1.8, 1.35, 0, "rescue"),
    (-6.8, -2.5, 2.4, 2.7, 2.32, 0, "arctic"),
    (-3., -9.7, 3.3, 1.7, 1.24, 0, "timber"),
    (-1.7, 8.8, 2.2, 2., 2.15, 0, "vermilion"),
    (5.3, 4.7, 2.3, 1.5, 1.2, 0, "timber"),
    (9.5, -.85, 2.9, 2.2, 2.45, 0, "slate"),
    (19.65, 8.2, 3.9, 1.55, 1.33, 0, "arctic"),
    (21.2, -9.2, 2.6, 3.4, 1.5, 0, "timber"),
    (-16.8, 23.75, 3.4, 2.6, 2.5, 0, "rescue"),
    (-8.6, 18.1, 2.4, 2.7, 1.27, 0, "ink"),
    (-.2, 23.7, 2.4, 2.5, 1.23, 1.44, "arctic"),
    (1., 18.25, 2.6, 1.88, 1.37, 1.44, "timber"),
    (7., 22.25, 3.1, 3.1, 2.54, 1.44, "vermilion"),
    (9.1, 16.8, 2.2, 2., 1.19, 1.44, "slate"),
    (17.6, 25., 3.8, 2.4, 1.55, 0, "rescue"),
    (-15.2, -22.5, 2.7, 4.1, 1.45, 0, "vermilion"),
    (-7.7, -26., 4.15, 2.25, 2.26, 0, "timber"),
    (-2.3, -20.5, 2.05, 3.1, 2.1, 0, "rescue"),
    (1.4, -16.7, 2.85, 2.1, 1.27, 0, "slate"),
    (6.6, -21.85, 3.65, 2.55, 1.48, 0, "rescue"),
    (10.8, -16.7, 2.4, 3.42, 2.44, 0, "arctic"),
    (14.2, -25., 2.8, 1.8, 1.36, 0, "timber"),
    (22.9, -25.65, 3.6, 2., 2.1, 0, "slate"),
]


def layout(stage):
    m,w=stage.marker,stage.wall
    w(0,0,59,61,.68,"yard",base=-.68,group="Apron")
    for k in [-1,1]:
        w(29.45*k,0,.9,61,3.55,"slate",group="Perimeter")
        w(0,30.45*k,58,.9,2.4,"ice",group="Perimeter")
    for x,y,dx,dy,h,color in WINGS:
        w(x,y,dx,dy,h,color)
    for x,y,dx,dy,h,z,color in CARGO:
        w(x,y,dx,dy,h,color,base=z,bevel=.042,group="Freight",
          surface="Wood" if color=="timber" else "Metal")
        for k in [-1,1]:
            m("cover",(x+k*(dx*.5+.65),y,z))
    # The radar deck has two approaches up the sides, a central staircase
    # and a maintenance ladder behind the main rack.
    w(4.75,20.5,13.5,12,1.44,"ice",group="Deck")
    for k in (-1,1):
        edge=-2 if k<0 else 11.5
        for j in range(8):
            x=edge+k*(7.5-j)*.42
            w(x,20.5,.42,7.55,.18*(j+1),"ice",group="Deck")
    for j in range(8):
        w(4.6,14.5-(7.5-j)*.42,3.65,.42,.18*(1+j),"ice",group="Deck")
    m("ladders",(3.5,26.74,0),height=1.44)
    # Freight terminal canopy and the transverse observation gallery.
    w(5,-20.65,19,13.6,.76,"slate",base=5.65,group="Gondola",surface="Metal")
    for x in (-3.55,13.55):
        for y in (-14.8,-26.55):
            w(x,y,.86,.86,5.65,"rescue",group="Gondola",surface="Metal")
    w(4.1,4.9,7.15,3.45,2.3,"arctic",base=4.45,group="Gallery")
    w(-4.42,-11.45,6.,3.5,.44,"slate",base=3.68,group="Gallery")
    # Two squad deployment lines facing each other along the X axis.
    for team,k in enumerate((-1,1)):
        for y in [0,-2,2,-4,4]:
            m("spawns",(k*(23.8+abs(y)*.53),y,.015),side=team,yaw=round(-k*pi/2,6))
    m("sites",(4.35,20.25,1.44),radius=4.35)
    m("sites",(4.4,-19.6,0),radius=4.42)
    for x,y,z in [(-19.9,.12,0),(-17.9,6.1,0),(-15.,-5.0,0),
                  (-22.,11.5,0),(-24.,-12.5,0),(-4.,-6.4,0),
                  (4.,18.8,1.44),(4.4,-18.6,0),(10.7,2.8,0)]:
        m("targets",(x,y,z))
    for x,y in [(-12.2,2.8),(-21.,-4.7),(-15.4,20.2),(-13.,-16.),
                (16.8,-11.8),(13.55,6.7),(12.64,24.9),(8.,-15.3)]:
        m("props",(x,y,0))
    for x in (-2.25,4.9,12.15):
        for y in (-16,-23.5):
            m("lights",(x,y,4.97),radius=8.,color=[1.52,1.1,.69])
    for x,y in [(-4.2,-11.4),(4.31,4.81),(-14,6.3),(13.45,-3.25),(-18.85,20.1)]:
        m("lights",(x,y,3.14),radius=5.9,color=[.56,1.04,1.52])


def blockout():
    reset()
    colors()
    stage=Stage("Fjell 12",[29,30],False)
    layout(stage)
    stage.finish("fjell_blockout")
