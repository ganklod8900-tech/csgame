"""Deterministic production of original Breakwater sound effects, no sampled sounds.
Use python3 tools/sound/synth.py with NumPy and SciPy.
"""
from pathlib import Path
from scipy.signal import butter,sosfilt
from scipy.io.wavfile import write
import numpy as np
RATE=48000
ROOT=Path(__file__).resolve().parents[2]/'assets/sounds'
ROOT.mkdir(parents=True,exist_ok=True)
rng=np.random.default_rng(7031)
tau=np.pi*2

def new(length):
    global t
    t = np.arange(round(length*RATE))/RATE
def env(at,decay,rise=.0006):
    x=np.maximum(t-at,0)
    return (1-np.exp(-x/rise))*np.exp(-x/decay)
def tone(freq,at,d,fall=0,rise=.0006):
    x=t-at
    return np.sin(tau*(x*freq+fall*d*(1-np.exp(-np.maximum(0,x)/d))))*env(at,d,rise)
def band(lo,hi):
    sig=sosfilt(butter(2,[lo,hi],fs=RATE,btype='bandpass',output='sos'),rng.normal(size=t.shape))
    return sig/np.std(sig)
def click(at, pitch=1.,gain=1.):
    return gain*(band(750,6000)*env(at,.004)+.35*sum(tone(freq*pitch,at,.012) for freq in (973,3650,5600)))
def render(name,x,peak=.85,echo=False):
    if echo:
        source=x.copy()
        for dt,amount in ((.045,.155),(.062,.103),(.121,.087),(.19,.045),(.244,.025)):
            n=int(dt*RATE)
            x[n:]+=amount*source[:-n]
    # Soft saturation, gentle release avoids loop boundary clicks.
    x=np.tanh(x*2.35/np.max(abs(x)))
    x*=np.minimum(1,(t[-1]-t)*60)
    x*=peak/np.max(abs(x))
    write(ROOT/(name+'.wav'),RATE,np.rint(x*32767).astype(np.int16))
    print(name,len(x))
for name,f,d,h in [('rift',102,.118,1.),('aster',157,.091,1.7),('kestrel',76,.243,.92),
                    ('flux',186,.055,1.2),('quarry',66,.177,.72),('burst',55,.34,.17)]:
    new(d*5+.4)
    x=1.12*tone(f,0,d*.52,265)+2.7*band(f*.55,f*1.38)*env(.003,d*.75)
    x+=band(340,1470)*env(0,d*.65)*1.6+band(1940,12000)*env(0,d*.14)*h*3.5
    x+=band(62,540)*env(.01,d*1.3,.03)*.95
    if name!='burst':
        x+=click(.044,.91,.69)+click(.064,1.42,.58)
    if name=='quarry':
        x+=click(.317)+.32*band(660,3000)*env(.34,.054)+click(.469,1.3,1.4)
    render(name,x,.93,True)
new(1.45)
render('reload',click(.023)+click(.076,.88)+band(420,3200)*env(.112,.071)*.33+click(.72,.68,1.23)+click(.76,1.21,.91)+click(1.053)+click(1.16,.95,1.32)+tone(230,.74,.057))
new(.38)
render('fin',band(312,2900)*env(0,.041,.07)+click(.091,1.7,.062))
render('throw',click(.006)+click(.084,1.5,.74)+band(320,700)*env(.087,.067)*.29)
render('confirm',tone(1094,0,.032)+tone(1641,.022,.06)+click(0,1.,.7),.68)
render('hit',click(0,1.8)+band(850,6410)*env(.002,.018)+tone(654,.002,.027))
render('tick',tone(1050,0,.038)+.14*tone(2100,.003,.057))
render('switch',click(0,.91)+click(.09,1.24,.68))
for name,f,q in [('stone',185,.017),('wood',120,.033),('metal',462,.113),('glass',2330,.092)]:
    for i in range(3):
        new(.49)
        s=band(43,144)*env(0,.051)*1.24+band(260,1600)*env(.002,.04)*.46
        s+=band(640,4300)*env(.051,.046,.006)*.31
        s+=tone(f*(1+i*.047),.007,q)*.77+tone(2.317*f,.035,q)*.51
        for _ in range(8):
            s+=click(rng.uniform(.008,.067),rng.uniform(.51,.9),.041)
        render(f'step_{name}{i}',s,.85)
    new(.49)
    render('impact_'+name,click(0,.9)+tone(f*2,0,q)+band(750,4750)*env(.003,.028)*.8)
new(1.15)
x=band(80,670)*env(.01,.11)+tone(76,0,.139,239)
for _ in range(18):
    x+=click(rng.exponential(.15),rng.uniform(.45,1.76),rng.uniform(.04,.41))
render('break',x)
render('online',sum(tone(f,i*.084,.155) for i,f in enumerate((659,988,1318))))
render('offline',sum(tone(f,i*.143,.162) for i,f in enumerate((1318,880,659))))
new(2.5)
render('mist',band(320,4130)*env(.003,.58,.064)+click(.009,.78))
new(16.)
waves=band(70,320)*.15+band(450,3100)*.041
x=waves*(.65+.15*np.sin(t*tau/4)+.28*np.cos(t*tau/8))
x+=.035*np.sin(t*tau*83)+.015*np.sin(t*tau*166)+.012*np.sin(t*tau*139)
for at in [3.48,3.91,12.2]:
    dt=np.maximum(t-at,0)
    x+=.387*np.sin(tau*(1120*dt-625*dt*dt+1.45*np.sin(28*dt)))*env(at,.107,.047)
render('coast',x*np.minimum(t*30,1),.63)
