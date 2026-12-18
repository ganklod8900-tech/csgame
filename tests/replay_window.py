"""Exercise replay controls in a real winit client on an isolated X11 display."""
from pathlib import Path
import subprocess as sp
import time
import sys
import re

root = Path(__file__).resolve().parents[1]
file = Path(sys.argv[1] if len(sys.argv) > 1 else ".run/archive/caldera.replay").resolve()
out = root/".run"/"playback"
out.mkdir(exist_ok=True, parents=True)
log = out/"client.log"

def x(*args):
    return sp.check_output(["xdotool", *map(str,args)],text=True).strip()

with log.open("wb") as trace:
    p = sp.Popen([root/"target/release/breakwater","--replay",file,"--preset","Low","--size","1104x621"],cwd=root,stdout=trace,stderr=sp.STDOUT)
    try:
        deadline = time.monotonic()+30
        while "GPU selected" not in log.read_text() and time.monotonic()<deadline and p.poll() is None:
            time.sleep(.1)
        assert "GPU selected" in log.read_text(),log.read_text()[-1300:]
        win=x("search","--pid",p.pid,"--name","BREAKWATER").splitlines()[-1]
        x("windowfocus",win)
        time.sleep(3)
        if "page=Pause" in log.read_text():
            x("key","Escape")
            time.sleep(1.4)
            assert "page=Play" in log.read_text(),log.read_text()[-500:]
        def keys(name, *sequence):
            for key in sequence:
                x("key","--delay",110,key)
                time.sleep(.5)
            time.sleep(1.55)
            sp.run(["import","-window",win,out/(name+".png")],check=True)
            assert p.poll() is None
        keys("pause","space","Home")
        keys("forward","Right","Right","v","Down")
        keys("play","space","Up","Up")
        keys("back","space","Left")
        trace_lines = log.read_text().splitlines()
        commands = [m.groups() for line in trace_lines if (m:=re.search(
            r"replay controls time=([\d.]+) speed=([\d.]+) paused=(true|false) id=(\d+)",line))]
        assert ("10.0","0.5","true","1") in commands, commands
        assert any(speed=="2.0" and state=="false" for _,speed,state,_ in commands)
        assert len(commands)>=2 and abs(float(commands[-2][0])-float(commands[-1][0])-5.)<.01
        print("Verified speed, camera, pause and seek, screenshots in",out)
    finally:
        p.terminate()
        p.wait(timeout=10)
