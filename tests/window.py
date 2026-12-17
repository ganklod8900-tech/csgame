"""X11 interaction test. Drive a real release winit client on an isolated display."""
from pathlib import Path
import subprocess as sp
import time
path=Path('.run')
path.mkdir(exist_ok=True)
log=path/'window.log'
out=log.open('w')
proc=sp.Popen(['target/release/breakwater','--size','1280x720','--preset','Low'],stdout=out,stderr=sp.STDOUT)
def x(*args):
    return sp.check_output(['xdotool',*map(str,args)],text=True).strip()
def wait_for(event, timeout=35):
    due=time.monotonic()+timeout
    while event not in log.read_text() and proc.poll() is None and time.monotonic()<due:
        time.sleep(.1)
    assert event in log.read_text(), log.read_text()[-1400:]
def shot(name):
    sp.run(['import','-window',win,str(path/(name+'.png'))],check=True)
def click(a,b):
    x('mousemove','--window',win,a,b)
    time.sleep(.75)
    x('click','1')
try:
    wait_for('GPU selected')
    win=x('search','--pid',proc.pid,'--name','BREAKWATER').splitlines()[-1]
    x('windowfocus',win)
    time.sleep(5)
    shot('welcome')
    click(222,278)
    time.sleep(3)
    shot('rules')
    click(231,500)
    wait_for('page=Play')
    time.sleep(3)
    x('key','b')
    wait_for('page=Arsenal')
    time.sleep(2.5)
    shot('supply')
    x('key','Escape')
    time.sleep(1.6)
    x('key','Escape')
    wait_for('page=Pause')
    time.sleep(2.5)
    shot('paused')
    print('Verified lobby -> local game -> shop -> game -> pause')
finally:
    proc.terminate()
    proc.wait(timeout=6)
    out.close()
