"""Exercise a release Tide Studio via X11 with an isolated project copy."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess as sp
import tempfile
import time

root = Path(__file__).resolve().parents[1]
shots = root / '.run' / 'studio'
shots.mkdir(parents=True,exist_ok=True)
log = shots / 'window.log'

def x(*args):
    return sp.check_output(['xdotool',*map(str,args)],text=True).strip()

def free():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        try:
            sock.bind(('127.0.0.1',29370))
            return True
        except OSError:
            return False

def stamp(p):
    return (p.stat().st_mtime_ns,hashlib.sha256(p.read_bytes()).hexdigest())

assert free(), "Port 29370 is already in use"
with tempfile.TemporaryDirectory(prefix='studio-') as tmp, log.open("wb") as stream:
    assets=Path(tmp)/'assets'
    shutil.copytree(root/'assets',assets)
    mapfile=assets/'maps/caldera.json'
    nav=assets/'maps/caldera.nav'
    gun=assets/'config/weapons/rift.json'
    stable=(stamp(nav),stamp(gun))
    def radius():
        return json.loads(mapfile.read_text())['sites'][0]['radius']
    original=radius()
    app=sp.Popen([root/'target/release/tide-editor','--size','1224x690','--nav'],
                 cwd=tmp,env={**os.environ,'BREAKWATER_ASSETS':str(assets)},
                 start_new_session=True,stdout=stream,stderr=sp.STDOUT)
    def wait(test, description):
        deadline=time.monotonic()+30
        while app.poll() is None and time.monotonic()<deadline:
            if test():
                return
            if 'studio operation failed' in log.read_text():
                break
            time.sleep(.08)
        raise RuntimeError(description+'\n'+log.read_text()[-1800:])
    def expect(s,count=1):
        wait(lambda:log.read_text().count(s)>=count,s)
    def shot(name):
        sp.run(['import','-window',win,shots/(name+'.png')],check=True)
    def point(a,b):
        x('mousemove','--window',win,a,b)
        time.sleep(.82)
    def click(a,b,hold=.16):
        point(a,b)
        x('mousedown','1')
        time.sleep(hold)
        x('mouseup','1')
        time.sleep(.82)
    try:
        expect('GPU selected')
        win=x('search','--pid',app.pid,'--name','Breakwater Studio').splitlines()[-1]
        x('windowfocus',win)
        time.sleep(6)
        shot('before')
        assert (shots/'before.png').stat().st_size>15000
        click(1024,219,hold=1.4)
        shot('edit')
        x('key','--delay',25,'ctrl+s')
        expect('scene saved',1)
        edited=radius()
        assert abs(edited-original)>.1, (edited,original)
        assert (stamp(nav),stamp(gun))==stable
        x('key','--delay',25,'ctrl+z')
        expect('op=Undo(false)')
        x('key','--delay',25,'ctrl+s')
        expect('scene saved',2)
        assert abs(radius()-original)<.001
        assert (stamp(nav),stamp(gun))==stable and not list(assets.rglob('*.tmp'))
        point(580,318)
        x('mousedown','3')
        expect('grabbing=true')
        x('keydown','w')
        time.sleep(1.3)
        x('keyup','w')
        x('mouseup','3')
        expect('grabbing=false')
        pos = re.findall(r'grabbing=(?:true|false) eye=Vec3\(([^)]+)\)',log.read_text())
        assert len(pos)>=2 and pos[-1]!=pos[-2],pos
        shot('camera')
        x('key','F6')
        expect('op=Play')
        time.sleep(1.3)
        click(541,22)
        expect('op=Pause')
        shot('pause')
        x('key','F6')
        expect('op=Stop')
        click(686,22)
        expect('Breakwater server ready listen=127.0.0.1:29370')
        wait(lambda:not free(),'local server failed to bind')
        time.sleep(2.1)
        shot('host')
        click(722,22)
        expect('op=Host',2)
        wait(free,'server still holds editor port')
        assert app.poll() is None and 'studio operation failed' not in log.read_text()
        print(f'PASS Studio site A {original} -> {edited} -> {radius()}, nav and weapon untouched, '
              'RMB camera, play/pause/stop and dedicated server lifecycle')
    finally:
        if app.poll() is None:
            os.killpg(app.pid,signal.SIGTERM)
        app.wait(timeout=10)
