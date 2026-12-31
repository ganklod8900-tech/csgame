"""Exercise the real squad HUD via X11. Use a private Xvfb display.
--remote starts an isolated server of the same build on a free loopback port.
"""
import argparse
from contextlib import ExitStack
import os
import re
from pathlib import Path
import shutil
import socket
import subprocess as sp
import tempfile
import time

from PIL import ImageGrab

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--wine", action="store_true")
parser.add_argument("--remote", action="store_true")
parser.add_argument("--map", choices=["caldera", "fjell"], default="fjell")
parser.add_argument("--bundle", type=Path)
parser.add_argument("--width", type=int, choices=[960,1280,1600], default=960)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
game = (args.bundle or root).resolve()
bin_dir = game if args.bundle else root / ("target/x86_64-pc-windows-gnu/release" if args.wine else "target/release")
test = ("win64" if args.wine else "native") + ("-server" if args.remote else "-bots")
out = root / ".run" / "callouts" / (test + "-" + args.map)
out.mkdir(parents=True, exist_ok=True)
for name in ("before","rally","danger","expired","failed"):
    (out / f"{name}.png").unlink(missing_ok=True)
env = dict(os.environ, BREAKWATER_ASSETS=str(game / "assets"))
runner = []
if args.wine:
    runner = [shutil.which("wine64") or shutil.which("wine")]
    if not runner[0]:
        parser.error("Pass --wine with a Wine installation on PATH")
    env["BREAKWATER_ASSETS"] = "Z:" + str(game / "assets").replace("/", chr(92))


def x(*params):
    return sp.check_output(["xdotool", *map(str, params)], text=True).strip()


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except sp.TimeoutExpired:
            process.kill()
            process.wait()


def wait(process, check, label, timeout=70):
    until = time.monotonic() + timeout
    while time.monotonic() < until and process.poll() is None:
        if check():
            return
        time.sleep(.07)
    raise AssertionError((label, process.poll(), out))


def launch(name, options):
    trace = out / (name + ".log")
    output = stack.enter_context(trace.open("wb"))
    exe = bin_dir / (name + (".exe" if args.wine else ""))
    p = sp.Popen([*runner, exe, *options], cwd=tmp, env=env, stdout=output, stderr=sp.STDOUT)
    stack.callback(stop, p)
    return p, lambda: trace.read_text(errors="replace")


def grab():
    return ImageGrab.grab((left, top, left + w, top + h), xdisplay=env["DISPLAY"]).convert("RGB")


def has_badge(im, tint):
    # Full-width life bar below the badge, near but outside the crosshair.
    pixels = im.crop((w//2-74, h//2-88, w//2+74, h//2-7))
    data = pixels.get_flattened_data() if hasattr(pixels,"get_flattened_data") else pixels.getdata()
    return sum(max(abs(a-b) for a,b in zip(px,tint)) < 8 for px in data) > 32


def pin(press, kind, tint):
    press()
    wait(client, lambda: "kind=" + kind in logs(), "received " + kind, 9)
    wait(client, lambda: has_badge(grab(), tint), "drawn " + kind, 6)
    grab().save(out / (kind.lower() + ".png"))


with ExitStack() as stack:
    tmp = stack.enter_context(tempfile.TemporaryDirectory(prefix="squad-window-"))
    common = ["--map", args.map, "--mode", "tdm", "--buy", "2"]
    flags = ["--bots", *common]
    if args.remote:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.bind(("127.0.0.1", 0))
            addr = "127.0.0.1:" + str(s.getsockname()[1])
        host, server_log = launch("breakwater-server", [*common, "--bind", addr,
                                  "--no-bots", "--wait", "0", "--receive-worker"])
        wait(host, lambda: "server ready" in server_log(), "server")
        flags = ["--connect", addr, "--map", args.map]
    display_width, display_height = map(int, x("getdisplaygeometry").split())
    x("mousemove", display_width // 2, display_height // 2)
    w, h = args.width, args.width * 9 // 16
    assert display_width >= w and display_height >= h
    client, logs = launch("breakwater", ["--size", f"{w}x{h}", "--preset", "Low", "--trace-input", *flags])
    wait(client, lambda: "full material set ready" in logs(), "assets")
    if args.remote:
        wait(client, lambda: "joined match" in logs(), "handshake")
    windows = x("search", "--onlyvisible", "--name", "BREAKWATER").splitlines()
    assert len(windows) == 1, "Use a dedicated Xvfb display"
    window = windows[0]
    x("windowfocus", window)
    geometry = dict(pair.split("=") for pair in x("getwindowgeometry", "--shell", window).splitlines())
    left, top = int(geometry["X"]), int(geometry["Y"])
    assert (int(geometry["WIDTH"]), int(geometry["HEIGHT"])) == (w,h)
    time.sleep(2.4)
    grab().save(out / "before.png")
    try:
        pin(lambda: x("click", 2), "Rally", (103,247,211))
        # A software-rendered screen grab can take longer than the entire
        # cooldown. The live UDP test exercises the boundary in server ticks.
        time.sleep(2.2)
        assert logs().count("squad callout") == 1, "a repeated snapshot played a cue twice"
        pin(lambda: x("key", "x"), "Danger", (255,119,70))
        time.sleep(5.35)
        wait(client, lambda: not has_badge(grab(), (255,119,70)), "expiry", 7)
        events = re.findall(r"squad callout .*?kind=(Rally|Danger) tick=(\d+)", logs())
        assert len(re.findall(r"squad callout .*? area=", logs())) == 2, logs()[-700:]
        assert [event[0] for event in events] == ["Rally","Danger"], events
        assert int(events[1][1]) - int(events[0][1]) >= 2 * 64, events
        grab().save(out / "expired.png")
    except BaseException:
        grab().save(out / "failed.png")
        raise
    assert not (Path(tmp) / "user/last-error.txt").exists()
    print("PASS", test, args.map, "middle button, X, squad badges and expiry", events)
