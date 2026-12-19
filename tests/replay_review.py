"""Exercise the release replay browser with X11 inputs, including a real seek.
Use the showcase bundled in the release, or an objective-only benchmarks/match.py
record with --objectives-only. Run inside an isolated display.
"""
import argparse
from pathlib import Path
import re
import subprocess as sp
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("record", type=Path)
parser.add_argument("--objectives-only", action="store_true")
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
out = root / ".run" / ("review-objectives" if args.objectives_only else "review-demo")
out.mkdir(exist_ok=True, parents=True)
log = out / "client.log"
pattern = r"replay controls time=([\d.]+) speed=[\d.]+ paused=(true|false) id=(\d+)"


def x(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True).strip()


def until(event, start=0, timeout=20):
    deadline = time.monotonic() + timeout
    while process.poll() is None and time.monotonic() < deadline:
        match = re.search(event, log.read_text()[start:])
        if match:
            return match
        time.sleep(.08)
    raise AssertionError((event, log.read_text()[-1900:]))


def click(a, b):
    x("mousemove", "--window", win, a, b)
    time.sleep(.65)
    x("click", "1")


def control(key=None, point=None):
    start = len(log.read_text())
    if key:
        x("key", "--delay", 110, key)
    else:
        click(*point)
    t, paused, camera = until(pattern, start).groups()
    return float(t), paused == "true", int(camera)


def capture(name):
    time.sleep(1.45)
    sp.run(["import", "-window", win, out / (name + ".png")], check=True)


with log.open("wb") as trace:
    process = sp.Popen([
        root / "target/release/breakwater", "--replay", args.record.resolve(),
        "--events", "--preset", "Low", "--size", "1104x621"
    ], cwd=root, stdout=trace, stderr=sp.STDOUT)
    try:
        until("GPU selected", timeout=45)
        win = x("search", "--pid", process.pid, "--name", "BREAKWATER").splitlines()[-1]
        x("windowfocus", win)
        count = int(until(r"replay index ready markers=(\d+)").group(1))
        assert count > 5
        x("mousemove", "--window", win, 15, 15)
        until("full material set ready", timeout=40)
        capture("all")
        next_round = control("Page_Down")[0]
        assert next_round > 0
        assert control("Page_Up")[0] == 0
        half, frozen, _ = control(point=(552, 103))
        assert half > 10 and frozen
        click(328, 143)
        capture("kills")
        if args.objectives_only:
            click(431, 144)
            capture("device")
        first, paused, camera = control(point=(440, 198))
        assert 0 < first < half and not paused, (first, paused)
        if not args.objectives_only:
            # The packaged Caldera showcase opens with Kite at 7.1875 s.
            assert camera == 7 and abs(first + 2.5 - 7.1875) < .001
        capture("lead")
        end, paused, _ = control("End")
        assert abs(end * .5 - half) < .35 and paused, (end, half, paused)
        capture("end")
        restart, paused, _ = control("space")
        assert restart == 0 and not paused
        assert control("space")[1]
        assert control("Home")[0] == 0
        second, paused, _ = control("Page_Down")
        assert second == next_round and second > first and paused
        assert control("Page_Up")[0] == 0
        for page in ["Review", "Play"]:
            cursor = len(log.read_text())
            x("key", "--delay", 110, "t")
            until("page=" + page, cursor)
        print(f"OK  {count} markers, {first:.3f}s POV {camera}, round 2 at {second:.3f}s, end {end:.3f}s")
    finally:
        process.terminate()
        process.wait(timeout=10)
