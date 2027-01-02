"""Try one click without any pointer motion after the menu appears or resizes.

Use Xvfb -noreset with xdotool and Pillow. Wine resize tests
also need rustc, the Win64 GNU target and MinGW. The first launch establishes
window geometry without assuming a specific decoration. Each case runs in
a clean profile with a single click and no retries.
"""
from argparse import ArgumentParser
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

from PIL import ImageGrab

root = Path(__file__).resolve().parents[1]
parser = ArgumentParser(description=__doc__)
parser.add_argument("--wine", action="store_true")
parser.add_argument("--bundle", type=Path)
parser.add_argument("--exe", type=Path)
parser.add_argument("--case", choices=["both", "startup", "resize"], default="both")
options = parser.parse_args()
game = options.bundle.resolve() if options.bundle else root
binary = game if options.bundle else root / ("target/x86_64-pc-windows-gnu/release"
                                            if options.wine else "target/release")
exe = (options.exe or binary / ("breakwater.exe" if options.wine else "breakwater")).resolve()
out = root / ".run" / ("pointer-win64" if options.wine else "pointer-native")
out.mkdir(exist_ok=True, parents=True)
env = dict(os.environ, BREAKWATER_ASSETS=str(game / "assets"))
command = [exe, "--size", "1280x720", "--preset", "Low", "--trace-input"]
if options.wine:
    runner = shutil.which("wine64") or shutil.which("wine")
    if not runner:
        parser.error("--wine requires Wine on PATH")
    command.insert(0, runner)
    env["BREAKWATER_ASSETS"] = "Z:" + str(game / "assets").replace("/", chr(92))


def x(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True).strip()


def position():
    point = dict(item.split(":") for item in x("getmouselocation").split())
    return int(point["x"]), int(point["y"])


def resize(window):
    if not options.wine:
        x("windowsize", window, 1024, 576)
        return
    # Ask Win32 to resize the client area. Changing only its parent X11
    # surface leaves Wine rendering the original window, cropped to fit.
    with tempfile.TemporaryDirectory(prefix="Tide resize ") as directory:
        tool = Path(directory) / "resize.exe"
        linker = os.getenv("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER",
                           "x86_64-w64-mingw32-gcc")
        sp.run(["rustc", "--edition", "2024", "--target", "x86_64-pc-windows-gnu",
                "-C", "linker=" + linker, root / "tests/win32_resize.rs",
                "-o", tool], check=True, timeout=90)
        sp.run([command[0], tool], env=env, check=True, timeout=45)


def geometry(window):
    parts = dict(item.split("=") for item in x("getwindowgeometry", "--shell", window).splitlines())
    return tuple(int(parts[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))


def capture(window):
    left, top, width, height = geometry(window)
    return ImageGrab.grab((left, top, left+width, top+height), xdisplay=env["DISPLAY"]).convert("RGB")


def at_home(picture, width, height):
    if picture.size != (width, height):
        return False
    # Left edge of the primary action and the Caldera venue picker.
    for a, b in [(90, 265), (1024, 72)]:
        pixel = picture.getpixel((round(a*width/1280), round(b*height/720)))
        if max(abs(x-y) for x, y in zip(pixel, (103, 247, 211))) > 6:
            return False
    return True


def run(name, initial=None):
    log = out / (name + ".log")
    window = None

    def wait_until(condition):
        limit = time.monotonic() + float(os.getenv("BW_UI_TIMEOUT", "150"))
        while proc.poll() is None and time.monotonic() < limit:
            if condition():
                return
            time.sleep(.15)
        raise AssertionError((name, log.read_text(errors="replace")[-900:]))

    if initial is None:
        x("mousemove", 1, 1)
    else:
        target = initial[0]+220, initial[1]+568
        x("mousemove", *target)
        assert position() == target, "Pointer reset between launches. Start Xvfb with -noreset."
    with tempfile.TemporaryDirectory(prefix="Tide pointer ") as profile, log.open("wb") as stream:
        proc = sp.Popen(command, cwd=profile, env=env, stdout=stream, stderr=sp.STDOUT)
        try:
            wait_until(lambda: "full material set ready" in log.read_text(errors="replace"))
            windows = x("search", "--onlyvisible", "--name", "BREAKWATER").splitlines()
            assert len(windows) == 1, "Use a dedicated display"
            window = windows[0]
            x("windowfocus", window)
            wait_until(lambda: at_home(capture(window), 1280, 720))
            left, top, _, _ = geometry(window)
            if initial is None:
                if options.case == "startup":
                    # Geometry probe only. Close normally via the existing button.
                    x("mousemove", left+220, top+568)
                else:
                    # Move BEFORE shrinking. The pointer stays on the same physical
                    # pixel, which now falls on Exit in the new layout.
                    x("mousemove", left+176, top+454)
                    resize(window)
                    wait_until(lambda: at_home(capture(window), 1024, 576))
                    assert position() == (left+176, top+454)
            else:
                assert (left, top) == initial, "Window manager changed the launch position"
                assert position() == (left+220, top+568)
            capture(window).save(out / (name + ".png"))
            x("click", 1)
            status = proc.wait(timeout=45)
            assert status == 0, (name, status)
            assert not (Path(profile) / "user/last-error.txt").exists()
            print("PASS", name, flush=True)
            return left, top
        except Exception:
            if window and proc.poll() is None:
                capture(window).save(out / (name + "-failure.png"))
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=30)


origin = run("probe" if options.case == "startup" else "resize")
if options.case != "resize":
    run("startup", origin)
