"""Exercise the match supply screen in a private game profile.
Windows uses only messages to this process's own client area. Linux
requires a dedicated Xvfb display with xdotool and Pillow.
"""
from argparse import ArgumentParser
from contextlib import ExitStack
from pathlib import Path
import os
import re
import subprocess as sp
import tempfile
import time

from windows_play import send, stop, wait

ROOT = Path(__file__).resolve().parents[1]
WIN = os.name == "nt"


def x(*parts):
    return sp.check_output(["xdotool", *map(str, parts)], text=True).strip()


class Controls:
    def __init__(self, process, width, height):
        self.proc = process
        self.w, self.h = width, height
        if not WIN:
            visible = x("search", "--onlyvisible", "--name", "BREAKWATER").splitlines()
            assert len(visible) == 1, "Use a private X11 display"
            self.window = visible[0]
            x("windowfocus", self.window)
            box = dict(pair.split("=") for pair in
                       x("getwindowgeometry", "--shell", self.window).splitlines())
            self.left, self.top = int(box["X"]), int(box["Y"])
            assert (int(box["WIDTH"]), int(box["HEIGHT"])) == (width, height)

    def key(self, name):
        if WIN:
            from ctypes import windll
            vk = {"Return": 13, "Right": 39, "Escape": 27}.get(name)
            if vk is None:
                vk = ord(name.upper())
            scan = windll.user32.MapVirtualKeyW(vk, 0)
            assert scan, name
            flags = (scan << 16) | (0x1000000 if name == "Right" else 0) | 1
            send(self.proc.pid, 0x100, vk, flags)
            send(self.proc.pid, 0x101, vk, flags | 0xC0000000)
        else:
            x("key", name)

    def click(self, u, v):
        k = min(self.w / 1110, self.h / 672, 1.6)
        point = (round(self.w / 2 + (u-520)*k), round(self.h / 2 + (v-306)*k))
        if WIN:
            code = (point[1] << 16) | point[0]
            send(self.proc.pid, 0x200, 0, code)
            time.sleep(.45)
            send(self.proc.pid, 0x201, 1, code)
            send(self.proc.pid, 0x202, 0, code)
        else:
            x("mousemove", self.left+point[0], self.top+point[1])
            time.sleep(.45)
            x("click", 1)

    def save(self, directory, name):
        if not WIN:
            from PIL import ImageGrab
            rect = self.left, self.top, self.left+self.w, self.top+self.h
            image = ImageGrab.grab(rect, xdisplay=os.environ["DISPLAY"]).convert("RGB")
            image.save(directory / (name + ".png"))


def run(game, bins, side, mode, size):
    w, h = size
    label = f"{side}-{mode}-{w}"
    out = ROOT / ".run" / "supply" / label
    out.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="Tide Supply ") as tmp, ExitStack() as jobs:
        env = dict(os.environ, BREAKWATER_ASSETS=str(game / "assets"), NO_COLOR="1")
        log = out / "play.log"
        stream = jobs.enter_context(log.open("wb"))
        binary = bins / ("breakwater.exe" if WIN else "breakwater")
        if not WIN:
            x("mousemove", 2, 2)
        p = sp.Popen([binary, "--bots", "--team", side, "--mode", mode, "--shop",
                      "--map", "fjell", "--size", f"{w}x{h}", "--trace-input",
                      "--preset", "Low", "--buy", "120"],
                     cwd=tmp, env=env, stdout=stream, stderr=sp.STDOUT)
        jobs.callback(stop, p)
        wait(p, log, "full material set ready", timeout=150)
        controls = Controls(p, w, h)
        time.sleep(1.25)

        def data():
            return log.read_text(encoding="utf-8", errors="replace")

        def receipt(n, state):
            until = time.monotonic() + 20
            while p.poll() is None and time.monotonic() < until:
                lines = [s for s in data().splitlines() if "supply receipt" in s]
                if len(lines) >= n:
                    assert re.search("ok=true.*" + state, lines[n-1]), lines
                    return
                time.sleep(.05)
            raise AssertionError(data()[-2000:])

        def count(n):
            time.sleep(.7)
            assert p.poll() is None and data().count("supply request") == n, data()[-1800:]
            assert data().count("supply receipt") == n and "page=Chat" not in data()

        def choose(number):
            controls.key(str(number))
            time.sleep(.45)
            controls.save(out, f"offer-{number}")

        try:
            if mode == "relay" and side == "cinder":
                choose(1)
                controls.key("Return")
                count(0)  # Rift costs more than the first-round budget.
                choose(8)
                controls.key("Right")
                time.sleep(.65)
                controls.save(out, "kit")
                controls.key("Return")
                receipt(1, "credits=520 armor=0 tool=true")
                controls.key("Return")
                count(1)  # Cannot buy a second kit.
                controls.click(560, 317)  # Plate is too expensive now.
                count(1)
                controls.click(124, 470)
                receipt(2, "credits=240 armor=0 tool=true")
                count(2)
            elif mode == "relay":
                choose(9)
                controls.key("Return")
                count(0)  # Defenders only.
                choose(6)
                controls.click(853, 501)
                receipt(1, "credits=250 armor=100 tool=false")
                controls.click(560, 317)
                count(1)
            else:
                choose(2)
                controls.key("Return")
                receipt(1, "")
                count(1)
                controls.key("Return")
                count(1)
                choose(9)
                controls.key("Return")
                count(1)
            controls.save(out, "purchased")
            controls.key("b")
            wait(p, log, "page=Play", 15)
            assert "page=Chat" not in data() and "ok=false" not in data()
            print("PASS", label, [s.split("supply receipt")[-1].strip()
                                   for s in data().splitlines() if "supply receipt" in s],
                  flush=True)
        except Exception:
            if p.poll() is None:
                controls.save(out, "failure")
            raise


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("--bundle", type=Path)
    options = cli.parse_args()
    folder = (options.bundle or ROOT).resolve()
    binaries = folder if options.bundle else ROOT / "target/release"
    for setup in [("cinder", "relay", (1280, 720)), ("sounder", "relay", (800, 450)),
                  ("sounder", "tdm", (960, 540))]:
        run(folder, binaries, *setup)
