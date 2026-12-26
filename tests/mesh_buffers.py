"""Compare framebuffers and buffer bytes from two builds on identical assets.
Use the same driver and the same resolution for each pair. The --reference
binary must have the older vertex layout and otherwise identical shaders.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--reference", type=Path, required=True)
parser.add_argument("--candidate", type=Path, default=root / "target/release/breakwater")
parser.add_argument("--out", type=Path)
args = parser.parse_args()
env = dict(os.environ, BREAKWATER_ASSETS=str(root / "assets"))
env.pop("TIDE_SHADER_DIR", None)
out = root / ".run/vertices"
out.mkdir(exist_ok=True, parents=True)


def run(exe, view, flags, name, frames):
    stem = out / f"{view}-{name}"
    image = stem.with_suffix(".png")
    bench = stem.with_suffix(".json")
    with stem.with_suffix(".log").open("wb") as log:
        sp.run([
            exe.resolve(), *flags, "--clean", "--size", "960x540", "--preset",
            "Competitive", "--frames", str(frames), "--capture", image,
            "--benchmark", bench
        ], cwd=root, stdout=log, stderr=sp.STDOUT, check=True, timeout=150, env=env)
    meta = json.loads(bench.read_text())
    assert meta["textures"][0] == meta["textures"][1] >= 9 and not meta["texture_errors"], meta
    assert meta["size"] == [960, 540] and meta["fixed_step"]
    return image, meta


cases = [
    ("fire", ["--test-play", "--no-cull", "--no-shadow-cache"], 5),
    ("reload", ["--test-play", "--gpu-cull", "--shadow-cache"], 32),
    ("coast", ["--tour", "54", "--gpu-cull", "--shadow-cache"], 6),
    ("site", ["--tour", "628", "--no-cull", "--no-shadow-cache"], 6),
    ("avenue", ["--tour", "1164", "--gpu-cull", "--shadow-cache"], 6),
]
report = []
for label, flags, frames in cases:
    left, a = run(args.reference, label, flags, "before", frames)
    right, b = run(args.candidate, label, flags, "after", frames)
    assert a["textures"] == b["textures"]
    assert a["adapter"] == b["adapter"]
    result = sp.run(["compare", "-metric", "AE", left, right, "null:"], text=True, stderr=sp.PIPE)
    if result.returncode > 1:
        raise RuntimeError(result.stderr)
    row = {"view": label, "frames": frames, "size": b["size"], "changed": int(result.stderr),
           "before_bytes": a["mesh_bytes"], "after_bytes": b["mesh_bytes"],
           "adapter": b["adapter"]}
    report.append(row)
    print(row, flush=True)
assert all(r["changed"] == 0 and r["after_bytes"] < r["before_bytes"] for r in report)
if args.out:
    args.out.write_text(json.dumps(report, indent=2) + "\n")
