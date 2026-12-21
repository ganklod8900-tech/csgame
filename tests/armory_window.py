"""Exercise the release arsenal on a private Xvfb display (xdotool and Pillow).

Run with --wine --bundle <unpacked Win64 game> to test the shipped executable,
or without arguments for a native developer build. No workspace settings used.
"""
from argparse import ArgumentParser
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

from PIL import ImageGrab, ImageChops

root = Path(__file__).resolve().parents[1]
cli = ArgumentParser(description=__doc__)
cli.add_argument("--wine", action="store_true")
cli.add_argument("--bundle", type=Path)
cli.add_argument("--preset", default="Medium")
args = cli.parse_args()
out = root / ".run" / ("armory-win64" if args.wine else "armory-native")
out.mkdir(exist_ok=True, parents=True)
log = out / "session.log"
MINT, ORANGE, OFF, HOT = (103,247,211), (255,119,70), (32,54,65), (244,247,235)
body = (562,101,1212,568)
step_line = (540,637,1211,665)


def x(*args):
    return sp.check_output(["xdotool", *map(str,args)], text=True).strip()


def grab():
    return ImageGrab.grab((left,top,left+1280,top+720), xdisplay=os.environ["DISPLAY"]).convert("RGB")


def wait(cond, desc, seconds=45):
    deadline = time.monotonic()+seconds
    while proc.poll() is None and time.monotonic() < deadline:
        picture = grab()
        if cond(picture):
            return picture
        time.sleep(0.11)
    grab().save(out/"failed.png")
    raise AssertionError((desc,log.read_text(errors="replace")[-680:]))


def near(pic, xy, color):
    return all(abs(a-b)<4 for a,b in zip(pic.getpixel(xy),color))


def wait_color(xy, color):
    return wait(lambda pic: near(pic,xy,color), (xy,color))


def click(xpos,ypos):
    x("mousemove","--window",win,xpos,ypos)
    x("click",1)


def pick(xpos,ypos, sample,color):
    click(xpos,ypos)
    wait_color(sample, HOT)
    x("mousemove","--window",win,314,118)
    return wait_color(sample,color)


def key(name):
    x("key","--clearmodifiers",name)


def cursor(pic):
    # Centre of the white scrub handle, independent of the text clock.
    points = [i for i in range(step_line[0],step_line[2]) if near(pic,(i,650),HOT)]
    return sum(points)/len(points) if points else -1


def seek(xpos):
    click(xpos,650)
    wait_color((1113,595),MINT)
    wait(lambda pic: abs(cursor(pic)-xpos) < 2, "seek")
    x("mousemove","--window",win,314,118)
    return wait(lambda pic: abs(cursor(pic)-xpos)<2 and near(pic,(xpos-8,650),MINT) and not near(pic,(xpos-6,650),HOT),"seek settled")


def changed(before,after,rect=body):
    diff=ImageChops.difference(before.crop(rect),after.crop(rect)).convert("L")
    return sum(diff.histogram()[18:])


def exercise():
    wait_color((855,58),MINT).save(out/"rifle.png")
    pick(1032,61,(984,58),MINT)
    wait_color((818,595),MINT)
    mid=seek(830)
    mid.save(out/"transfer.png")
    key("Right")
    step=wait(lambda pic: 835<cursor(pic)<840, "step forward")
    assert abs(cursor(step)-830-657/(60*1.55))<1.6
    key("Left")
    wait(lambda pic: abs(cursor(pic)-830)<1.5,"step back")
    key("Home")
    wait(lambda pic: 543<cursor(pic)<551,"first")
    key("End")
    wait(lambda pic: 1200<cursor(pic)<1207,"last")
    key("space")
    wait_color((1113,595),OFF)
    wait(lambda pic: 552<cursor(pic)<1199,"resume")
    key("space")
    wait_color((1113,595),MINT)
    # The same instant on both suits and on a second weapon.
    pick(1162,61,(1115,58),ORANGE)
    pick(242,246,(85,240),MINT)
    pick(979,610,(911,595),MINT)
    bolt=seek(1090)
    bolt.save(out/"cycle.png")
    assert changed(mid,bolt)>25000
    # Rate controls remain usable while paused and do not jump to another time.
    speedbox=(1050,592,1094,623)
    for i in range(3):
        before=grab()
        after=pick(1070,609,(1054,595),OFF)
        assert changed(before,after,speedbox)>16 and abs(cursor(after)-1090)<2
    for name,y in [("kestrel",300),("flux",357),("quarry",417)]:
        select=pick(242,y,(85,y),MINT)
        assert abs(cursor(select)-1090)<2
        select.save(out/f"{name}.png")
    pump=seek(687)
    pump.save(out/"pump.png")
    x("mousemove","--window",win,850,334)
    x("mousedown",1)
    try:
        for xpos in (862,877,901,921,947):
            x("mousemove","--window",win,xpos,334)
            time.sleep(0.22)
    finally:
        x("mouseup",1)
    turned=wait(lambda pic:changed(pump,pic)>25000,"rotation")
    assert abs(cursor(turned)-687)<2
    turned.save(out/"turned.png")
    x("click","--repeat",2,"--delay",90,1)
    wait(lambda pic:changed(pump,pic)<3500,"restore angle")
    pick(242,475,(85,475),MINT)
    wait(lambda pic:not near(pic,(911,595),MINT),"blade has no loader").save(out/"blade.png")
    pick(242,181,(85,177),MINT)
    wait_color((911,595),MINT)
    key("Escape")
    wait(lambda pic: not near(pic,(1115,58),ORANGE) and not near(pic,(85,177),MINT),"return to menu")
    print("PASS: real arsenal, both squads, five reloads, stepping, transport, orbit, reset and exit",flush=True)


with tempfile.TemporaryDirectory(prefix="bw-armory-") as temp:
    parent=(args.bundle or root).resolve()
    exe=parent if args.bundle else root/("target/x86_64-pc-windows-gnu/release" if args.wine else "target/release")
    command=[exe/("breakwater.exe" if args.wine else "breakwater"),
             "--inventory","--size","1280x720","--preset",args.preset]
    env=dict(os.environ)
    assets=parent/"assets"
    if args.wine:
        command.insert(0,shutil.which("wine64") or shutil.which("wine"))
        env["BREAKWATER_ASSETS"]="Z:"+str(assets).replace("/","\\")
    else:
        env["BREAKWATER_ASSETS"]=str(assets)
    x("mousemove",200,100)
    with log.open("wb") as trace:
        proc=sp.Popen(command,cwd=temp,env=env,stdout=trace,stderr=sp.STDOUT)
        try:
            deadline=time.monotonic()+120
            while proc.poll() is None and time.monotonic()<deadline:
                if "full material set ready" in log.read_text(errors="replace"):
                    break
                time.sleep(.15)
            else:
                raise AssertionError(log.read_text(errors="replace")[-720:])
            wins=x("search","--onlyvisible","--name","BREAKWATER").splitlines()
            assert len(wins)==1, "Use a dedicated Xvfb display"
            win=wins[0]
            x("windowfocus",win)
            sz=dict(s.split("=") for s in x("getwindowgeometry","--shell",win).splitlines())
            assert (sz["WIDTH"],sz["HEIGHT"])==("1280","720"),sz
            left,top=int(sz["X"]),int(sz["Y"])
            exercise()
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=30)
