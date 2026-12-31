"""Drive the actual client on an isolated Xvfb display. No user profile is touched.
Run after a release build, or use --wine --bundle <directory> on the Windows ZIP.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

from PIL import ImageGrab

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--bundle", type=Path)
parser.add_argument("--wine", action="store_true")
args = parser.parse_args()
parent = (args.bundle or root).resolve()
exe = parent if args.bundle else root / ("target/x86_64-pc-windows-gnu/release" if args.wine else "target/release")
artifacts = root / ".run" / ("fjell-win64" if args.wine else "fjell-native")
artifacts.mkdir(parents=True, exist_ok=True)
command = [exe / ("breakwater.exe" if args.wine else "breakwater"),
           "--size", "1280x720", "--preset", "Low"]
env = dict(os.environ, BREAKWATER_ASSETS=str(parent / "assets"))
if args.wine:
    command.insert(0, shutil.which("wine64") or shutil.which("wine"))
    env["BREAKWATER_ASSETS"] = "Z:" + str(parent / "assets").replace("/", chr(92))
colors = {"caldera": (103,247,211), "fjell": (255,119,70)}
mint = colors["caldera"]


def x(*params):
    return sp.check_output(["xdotool", *map(str,params)], text=True).strip()


def near(picture, x, y, color):
    return all(abs(a-b)<6 for a,b in zip(picture.getpixel((x,y)),color))


def session(cwd, restored):
    name = "restore" if restored else "switch"
    log = artifacts / (name + ".log")
    def check(condition, label):
        deadline = time.monotonic() + 90
        while game.poll() is None and time.monotonic() < deadline:
            result = condition()
            if result:
                return result
            time.sleep(.12)
        if window:
            grab().save(artifacts / "failed.png")
        raise AssertionError((label, log.read_text(errors="replace")[-1450:]))

    def wait_for(token, count=1):
        check(lambda: log.read_text(errors="replace").count(token)>=count, token)

    def grab():
        return ImageGrab.grab((left,top,left+1280,top+720),xdisplay=env["DISPLAY"]).convert("RGB")

    def picture(label, ok):
        check(lambda: ok(grab()), label)
        grab().save(artifacts / (label+".png"))

    def click(a,b):
        x("mousemove","--window",window,a,b)
        x("click",1)

    def home(venue, label):
        # Thin color strip on the map selector and the primary match button.
        picture(label,lambda p: near(p,1024,72,colors[venue]) and near(p,90,265,mint))

    def select(venue, tag, count):
        click(1100,77)
        wait_for('switched arena map="'+venue+'"',count)
        home(venue,tag)
        assert json.loads((cwd/"user/preferences.json").read_bytes())["venue"] == venue

    window = None
    with log.open("wb") as trace:
        # The first run leaves the X pointer on Exit. Moving to the same
        # coordinates in a new Wine window need not generate CursorMoved.
        # Begin outside the client so the first click includes real motion.
        x("mousemove", 1, 1)
        game = sp.Popen(command,cwd=cwd,env=env,stdout=trace,stderr=sp.STDOUT)
        try:
            wait_for("full material set ready")
            venue = "fjell" if restored else "caldera"
            wait_for('loaded arena map="'+venue+'"')
            wins=x("search","--onlyvisible","--name","BREAKWATER").splitlines()
            assert len(wins)==1, "Use a dedicated display without other game windows"
            window=wins[0]
            x("windowfocus",window)
            geometry=dict(s.split("=") for s in x("getwindowgeometry","--shell",window).splitlines())
            assert (geometry["WIDTH"],geometry["HEIGHT"])==("1280","720")
            left,top=int(geometry["X"]),int(geometry["Y"])
            home(venue, name)
            if not restored:
                select("fjell","first",1)
                select("caldera","port",1)
                select("fjell","return",2)
                click(161,399)
                wait_for("page=Play")
                picture("target",lambda p: near(p,24,670,mint) and p.getpixel((598,419))[0]>140)
                x("key","Escape")
                wait_for("page=Pause")
                picture("pause",lambda p: any(near(p,px,y,mint) for y in (145,151,158,162) for px in range(470,612,3)))
                click(526,347)
                wait_for("page=Home")
                home("fjell","back")
            click(220,568)
            try:
                status = game.wait(timeout=30)
            except sp.TimeoutExpired:
                grab().save(artifacts / (name + "-exit.png"))
                raise
            assert status == 0, (name, status)
        finally:
            if game.poll() is None:
                game.terminate()
                game.wait(timeout=30)
        assert not (cwd/"user/last-error.txt").exists()
        print("PASS",name,flush=True)


with tempfile.TemporaryDirectory(prefix="tide-switch-") as temp:
    for restore in [False,True]:
        session(Path(temp),restore)
