"""Author repeatable coastal cloud cover and paving wear in Blender.
RGB encodes low cloud optical thickness, sunlight on the billows and
upper-level wisps. The fourth channel supplies low-frequency material variation.
"""
from kit import *
import numpy as np

def fields(width,seed):
    rng=np.random.default_rng(seed)
    v,u=np.mgrid[0:width,0:width]/width
    def noise(nx,ny=None,dx=0.,dy=0.):
        ny=ny or nx
        f=rng.normal(0.,1.,(ny,nx))
        a=(u+dx)*nx;c=(v+dy)*ny
        x=np.floor(a).astype(int);y=np.floor(c).astype(int)
        s=a-x;t=c-y
        s=s*s*(3.-2.*s);t=t*t*(3.-2.*t)
        return ((1-t)*((1-s)*f[y%ny,x%nx]+s*f[y%ny,(x+1)%nx])+
                    t*((1-s)*f[(y+1)%ny,x%nx]+s*f[(y+1)%ny,(x+1)%nx]))
    return noise

def build():
    from surfaces import write
    reset()
    n=512
    noise=fields(n,2027)
    dx=.028*noise(6,9)+.008*noise(26)
    dy=.024*noise(5,12)+.006*noise(22)
    large=noise(6,9,dx,dy)*.64+noise(13,17,dx,dy)*.39+noise(21,28,dx,dy)*.25
    billows=sum((.44**i)*abs(noise(33*2**i,36*2**i,dx,dy)) for i in range(4))
    density=large+(.82-billows)*.45+.048*noise(200,240)
    # Overcast edges are soft. The side facing the afternoon sun stays warm.
    density=np.clip(.47+density*.27,0.,1.)
    lit=np.zeros((n,n))
    for d,w in [(2,.71),(5,.68),(12,.57),(24,.31)]:
        lit+=(density-np.roll(density,(d,-d//2),axis=(0,1)))*w
    lit=np.clip(.58+lit*.94-.25*density,0.,1.)
    cirrus=noise(7,34,dx,dy)*.55+noise(14,71,dx,dy)*.35+noise(29,167,dx,dy)*.22
    cirrus=np.clip(.4+cirrus*.32,0.,1.)
    variation=np.clip(.5+noise(4)*.21+noise(9)*.14+noise(36)*.071+noise(196)*.031,0.,1.)
    sky=write("atmosphere",np.dstack([density,lit,cirrus,variation]))
    sky.use_fake_user=True;sky.pack()
    sky['tide_channels']='cloud density | direct light | cirrus | material breakup'
    save('materials/atmosphere')

def apron(x,z,occ):
    """Silt near raised surfaces, mottled concrete, worn service lanes."""
    noise=fields(x.shape[0],754)
    stain=noise(8)*.52+noise(26)*.4+noise(104)*.21+noise(442)*.11
    silt=(1-np.exp(-occ*.81))*(.39+np.clip(stain,-.6,.8)*.22)
    tracks=np.zeros_like(x)
    # Follow two bends from the unloading aisles past service doors.
    for sign in (-1,1):
        line=x-sign*(3.51+np.cos(z*.26)*1.04+np.tanh(z*.17)*.65)
        wear=np.exp(-((abs(line)-.88)/.24)**2)
        tracks+=wear*(.5+.19*noise(6,25))*(np.abs(z)>11)
        curve=np.sqrt((x-sign*14.)**2+(abs(z)-18.)**2)
        tracks+=np.exp(-((abs(curve-8.)-.9)/.25)**2)*.51
    return np.clip(.64-.18*stain-silt-.24*tracks,0,1)
