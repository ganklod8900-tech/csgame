"""Exercise replay-only lenses through a real winit window on a private X display."""
import argparse
from pathlib import Path
import re
import subprocess as sp
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("record",type=Path)
opts = parser.parse_args()
root = Path(__file__).resolve().parents[1]
exe = root / "target/release/breakwater"
out = root / ".run/camera-test"
out.mkdir(exist_ok=True, parents=True)
log = out / "client.log"
pattern = re.compile(r"recorded view mode=(\w+) t=([\d.]+) slot=(\d+) first=(true|false) "
                     r"x=([-\de.]+) y=([-\de.]+) z=([-\de.]+) yaw=([-\de.]+) pitch=([-\de.]+) fov=([\d.]+)")

def x(*args):
    return sp.check_output(["xdotool", *map(str,args)],text=True).strip()

def until(mode, at=0, test=lambda data:True):
    deadline = time.monotonic()+45
    while process.poll() is None and time.monotonic()<deadline:
        for m in pattern.finditer(log.read_text()[at:]):
            if m[1]!=mode:
                continue
            data = tuple(map(float,m.groups()[4:]))
            if test(data):
                return (int(m[3]),float(m[2]),m[4]=="true",data)
        time.sleep(.08)
    raise AssertionError((mode,log.read_text()[-1200:]))

def key(k,mode):
    at = len(log.read_text())
    x("key","--delay",100,k)
    return until(mode,at)

# Rejection must happen before opening a live connection or creating a window.
for command in (["--camera","map"],["--seek","5"],["--replay",opts.record,"--seek","NaN"],
                ["--replay",opts.record,"--bots"],["--replay",opts.record,"--camera","invalid"]):
    p = sp.run([exe,*command],cwd=root,stdout=sp.PIPE,stderr=sp.STDOUT,timeout=10)
    assert p.returncode and b"GPU selected" not in p.stdout and b"--" in p.stdout, p.stdout[-500:]

with log.open("wb") as trace:
    process=sp.Popen([exe,"--replay",opts.record.resolve(),"--seek","4","--preset","Low",
                      "--trace-input","--size","1104x621"],cwd=root,stdout=trace,stderr=sp.STDOUT)
    try:
        slot,t,inside,eye=until("Player")
        assert (slot,t,inside)==(0,4.,True)
        win=x("search","--pid",process.pid,"--name","BREAKWATER").splitlines()[-1]
        x("windowfocus",win)
        slot,t,inside,boom=key("c","Follow")
        assert t==4. and not inside and boom[:3]!=eye[:3]
        _,t,inside,free=key("c","Free")
        assert not inside and t==4. and free==boom
        at=len(log.read_text())
        x("keydown","e")
        try:
            _,t,_,fly=until("Free",at,lambda p:p[1]>free[1]+.05)
        finally:
            x("keyup","e")
        assert t==4.
        at=len(log.read_text())
        x("click","4")
        _,t,_,zoom=until("Free",at,lambda p:p[-1]<fly[-1])
        assert t==4.
        _,t,inside,above=key("m","Map")
        assert t==4. and not inside and above[1]>70.
        _,_,_,resume=key("m","Free")
        assert resume==zoom
        key("m","Map")
        slot,t,inside,_=key("6","Player")
        assert (slot,t,inside)==(5,4.,True)
        at=len(log.read_text())
        x("key","--delay",100,"Right")
        until("Player",at)
        deadline=time.monotonic()+20
        while "recorded view mode=Player t=9.0 slot=5" not in log.read_text()[at:]:
            assert time.monotonic()<deadline,log.read_text()[-900:]
            time.sleep(.08)
        print("PASS replay lenses, paused flight, wheel, overhead, restore, direct POV, seek and CLI guards")
    finally:
        process.terminate()
        process.wait(timeout=10)
