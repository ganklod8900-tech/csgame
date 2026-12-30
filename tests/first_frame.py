"""Read HUD landmarks from the first presented frame, before any resize event.

Requires Pillow. Use --wine --bundle PATH for a fresh Windows game folder.
"""
from argparse import ArgumentParser
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
MINT = (103, 247, 211)
ORANGE = (255, 119, 70)


def check(path, size):
    with Image.open(path) as image:
        width, height = image.size
        assert (width, height) == size
        pixels = image.load()
        # These 16:9 captures have 800 virtual HUD units vertically.
        def mark(label, x1, y1, x2, y2, expected, tolerance=8):
            unit = height / 800
            count = sum(
                all(abs(a-b) <= tolerance for a, b in zip(pixels[x, y], expected))
                for y in range(int(y1 * unit), round(y2 * unit))
                for x in range(int(x1 * unit), round(x2 * unit))
            )
            assert count >= max(3, round(12 * unit * unit)), (label, path, count)

        right = width * 800 / height
        mark("radar", 30, 30, 178, 178, MINT)
        mark("armed timer", right / 2 - 40, 27, right / 2 + 40, 63, ORANGE)
        mark("health", 23, 718, 29, 776, MINT)
        mark("critical HP", 38, 731, 60, 754, ORANGE)
        mark("ammo digits", right - 150, 722, right - 92, 762, (244, 247, 235))
        # At 450p the bar is 1.69 pixels thick and both rows can be
        # antialiased against the dark panel. Check the digits separately.
        mark("magazine", right - 139, 765, right - 44, 770, MINT, tolerance=40)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--wine", action="store_true")
    parser.add_argument("--bundle", type=Path)
    args = parser.parse_args()
    game = args.bundle.resolve() if args.bundle else ROOT
    win = args.wine or os.name == "nt"
    binary = game if args.bundle else ROOT / ("target/x86_64-pc-windows-gnu/release"
                                             if args.wine else "target/release")
    exe = binary / ("breakwater.exe" if win else "breakwater")
    out = ROOT / ".run" / ("first-win64" if win else "first-native")
    out.mkdir(parents=True, exist_ok=True)
    prefix = []
    env = dict(os.environ)
    env.pop("BREAKWATER_ASSETS", None)
    if args.wine:
        wine = shutil.which("wine64") or shutil.which("wine")
        if not wine:
            parser.error("Wine is required with --wine")
        prefix.append(wine)
    for size in [(1600, 900), (800, 450), (1280, 720)]:
        label = "%dx%d" % size
        with tempfile.TemporaryDirectory(prefix="Tide HUD ") as temp:
            work = Path(temp)
            # Wine maps the host filesystem via Z:. Paths relative to the
            # private current directory work on native Windows too.
            assets = os.path.relpath(game / "assets", work) if args.wine else str(game / "assets")
            replay = game / "replays/fjell.replay"
            record = os.path.relpath(replay, work) if args.wine else str(replay)
            if args.wine:
                assets = assets.replace("/", "\\")
                record = record.replace("/", "\\")
            cmd = [*prefix, exe, "--replay", record, "--camera", "player", "--pov", "3",
                   "--seek", "138.06", "--size", label, "--preset", "Low", "--frames", "1",
                   "--capture", "current.png"]
            with (out / (label + ".log")).open("wb") as log:
                subprocess.run(cmd, cwd=work, env=dict(env, BREAKWATER_ASSETS=assets),
                               stdout=log, stderr=subprocess.STDOUT, check=True,
                               timeout=float(os.getenv("BW_PROCESS_TIMEOUT", "180")))
            path = out / (label + ".png")
            shutil.copyfile(work / "current.png", path)
            check(path, size)
            print("PASS", label, "radar, timer, health and magazine", flush=True)


if __name__ == "__main__":
    main()
