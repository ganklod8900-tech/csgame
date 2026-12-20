"""Caldera mid-route equipment. All details fit around the existing cover.
Blender world space, Z up. The west bank filters water, the east bank relays power.
"""
from math import pi
from kit import mat


def finish():
    mat('filter','225864',.57,.41,2)
    mat('oiling','422e28',.51,.42,2)
    mat('plinth','586066',.86,.04,1)
    mat('painted_steel','d8ddc9',.54,.34,2)
    mat('seal','152328',.78,.02,5)
    mat('grip','252f34',.94,.14,3)
    mat('alarm','ff982d',.32,.1,0,.37)


def bulkhead(g,k):
    """Horizontal equipment cabinets on either flank of mid."""
    b,t=g.box,g.tube
    x=12*k
    skin='filter' if k<0 else 'oiling'
    color='cyan' if k<0 else 'oxide'
    lamp='indicator' if k<0 else 'alarm'
    label='04' if k<0 else '08'
    b((x,0,.147),(2.149,7.135,.286),'plinth',b=.049)
    b((x,0,.365),(2.105,7.076,.182),'seal')
    b((x,0,2.772),(2.092,7.094,.131),'charcoal')
    b((x,0,2.88),(2.119,7.12,.103),'painted_steel',b=.024)
    for i in (-1,0,1):
        y=i*2.167
        b((x,y,2.941),(1.64,1.97,.032),'galvanized')
        for j in range(7):
            b((x,y-.653+j*.215,2.963),(1.373,.148,.019),'charcoal')
    for flank in (-1,1):
        u=x+flank
        yaw=flank*pi/2
        # Rolled corner caps and the small fire service access doors.
        for end in (-1,1):
            y=end*3.454
            b((u,y,1.512),(.175,.22,2.58),'galvanized',b=.028)
            b((u+.095*flank,y,1.524),(.021,.089,2.207),'seal')
            for z in (.55,2.547):
                b((u+.016*flank,y,z),(.188,.234,.131),'gold')
                t((u+.103*flank,y,z),(u+.115*flank,y,z),.043,'charcoal',6)
        for i in range(-3,4):
            v=i*.913
            b((u+.014*flank,v,1.558),(.031,.874,2.176),skin)
            b((u+.033*flank,v,1.558),(.013,.782,2.062),
              'sea' if k<0 else 'oxide')
            # Alternate deep vertical filter ribs and access doors.
            if abs(i)==3:
                b((u+.043*flank,v,1.542),(.022,.71,1.813),'seal')
                for j in range(11):
                    b((u+.063*flank,v,.811+j*.147),(.068,.729,.065),
                      'galvanized', (0,-.332*flank,0))
                continue
            for dy in (-.31,.31):
                b((u+.05*flank,v+dy,1.501),(.027,.063,1.638),skin)
            if i:
                for z in (.737,2.275):
                    b((u+.065*flank,v-.365, z),(.045,.135,.137),'steel')
                    t((u+.082*flank,v-.367,z-.082),(u+.082*flank,v-.367,z+.082),.037,'charcoal',7)
                b((u+.044*flank,v+.225,1.38),(.025,.108,.298),'charcoal')
                b((u+.07*flank,v+.225,1.38),(.04,.076,.163),'zircon')
            else:
                b((u+.045*flank,v,1.61),(.018,.612,.74),'painted_steel')
                g.text(label,(u+.056*flank,v,1.61),.551,'charcoal',yaw)
                b((u+.053*flank,v,2.163),(.02,.492,.114),lamp)
        b((u+.059*flank,0,2.54),(.025,6.55,.088),color)
        for i in (-1,1):
            y=3.5*flank
            b((x+i*.812,y+.029*flank,1.61),(.083,.091,2.119),'galvanized')
        b((x,y+.018*flank,1.56),(1.46,.051,2.044),'vent')
        b((x,y+.051*flank,1.63),(1.352,.026,1.758),skin)
        b((x,y+.069*flank,2.13),(1.2,.019,.485),'seal')
        for j in range(5):
            b((x,y+.094*flank,1.947+.087*j),(1.16,.056,.027),'steel')
        b((x,y+.084*flank,1.426),(1.13,.032,.618),color)
        g.text('H2O' if k<0 else 'AC',(x,y+.105*flank,1.412),.556,'foam',pi if flank>0 else 0)
        b((x,y+.063*flank,.865),(.64,.049,.22),'seal')
        for j in range(4):
            b((x-.212+j*.142,y+.093*flank,.871),(.085,.022,.106),lamp if j==2 else 'steel')


def blocks(g,x,y,h,team):
    """The low concrete cover is a pair of precast service ducts."""
    b,t=g.box,g.tube
    col='cyan' if team<0 else 'oxide'
    b((x,y,.063),(4.052,1.665,.116),'plinth')
    b((x,y,h-.036),(4.037,1.64,.083),'chalk',b=.024)
    for m in (-1,1):
        yy=y+.805*m
        b((x,yy,.27),(3.934,.024,.124),'plinth')
        b((x,yy,h-.176),(3.89,.025,.063),col)
        b((x,yy,h*.51),(.029,.026,h*.867),'plinth')
        for d in (-1,1):
            for i in (0,1):
                xx=x+d*(.317+1.29*i)
                t((xx,yy-.022*m,h*.612),(xx,yy+.014*m,h*.612),.056,'plinth',9)
                t((xx,yy+.013*m,h*.612),(xx,yy+.021*m,h*.612),.032,'seal',9)
            xx=x+d*1.78
            b((xx,yy+.015*m,h*.47),(.239,.035,.359),'seal')
            for v in (-.075,.075):
                b((xx,yy+.035*m,h*.47+v),(.174,.014,.08),'signal')
        xx=x+2*m
        b((xx,y,h*.527),(.042,1.14,.411),'plinth')
        b((xx+.026*m,y,h*.527),(.021,1.067,.263),'signal')
        for j in range(4):
            b((xx+.042*m,y+(j-1.5)*.239,h*.527),(.015,.118,.263),'grip',(.348,0,0))
        # The lid seams sit clear of the top face. Each lid is removable.
        b((x+m*.975,y,h+.013),(1.842,1.405,.026),'plinth')
        b((x+m*.975,y,h+.031),(1.751,1.329,.019),'quay')
        for sign in (-1,1):
            b((x+m*1.56,y+.466*sign,h+.045),(.273,.129,.019),'grip')
            b((x+m*1.56,y+.466*sign,h+.064),(.235,.045,.022),'steel')


def stairs(g):
    b,t=g.box,g.tube
    x=-23.8
    for k in (-1,1):
        for i in range(7):
            z=.18*(i+1)
            y=5+k*(5+(6.5-i)*.38)
            for j in range(-2,3):
                # Nonslip treads, separated risers and corner reflectors.
                xx=x+j*1.68
                b((xx,y,z+.004),(1.606,.187,.008),'plinth')
                for v in (-.047,.047):
                    b((xx,y+v,z+.009),(1.527,.021,.005),'grip')
                if j!=2:
                    b((xx+.84,y+.191*k,z-.082),(.017,.006,.159),'basalt')
            for s in (-1,1):
                b((x+s*3.949,y+.194*k,z-.079),(.304,.008,.083),'gold')
        # Two side channels face the steps. Keep the approach clear.
        for e in (-1,1):
            xx=x+5.18*e
            yy=5+5*k
            b((xx,yy+.013*k,.418),(1.777,.026,.632),'plinth')
            b((xx,yy+.041*k,.74),(1.759,.028,.141),'gold')
            for i in range(7):
                b((xx-.717+.239*i,yy+.062*k,.74),(.122,.022,.138),'charcoal',(0,-k*.41,0))
            b((xx,yy+.038*k,1.041),(1.778,.034,.097),'vent')
            b((xx,yy+.061*k,1.041),(.489,.019,.045),'light')
            for dx in (-.613,.613):
                t((xx+dx,yy-.021*k,.342),(xx+dx,yy+.044*k,.342),.055,'seal',9)
        xx=-17.594
        yy=5+2.73*k
        b((xx,yy,.647),(.047,4.43,.886),'plinth')
        b((xx+.035,yy,1.13),(.038,4.44,.138),'signal')
        for i in range(-7,8):
            b((xx+.026,yy+i*.277,.633),(.054,.199,.611),'basalt')


def build(g):
    finish()
    for k in (-1,1):
        bulkhead(g,k)
        blocks(g,15*k,-2.7,1.6,k)
        blocks(g,9*k,2.7,1.25,k)
    stairs(g)

