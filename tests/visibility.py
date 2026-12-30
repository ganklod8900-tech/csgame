"""Compare reference and culled pixels at native resolution, with optional sparse batching."""
import argparse
import json
from pathlib import Path
import os
import subprocess as sp

root = Path(__file__).resolve().parents[1]
os.chdir(root)
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--map", choices=["caldera", "fjell"], default="caldera")
parser.add_argument("--sparse", action="store_true",
                    help="Compare the same reference against sparse batching and normal GPU culling")
options = parser.parse_args()
venue = options.map
folder = Path(".run/visibility") / venue
folder.mkdir(exist_ok=True, parents=True)
client = os.getenv("BW_CLIENT", "target/release/breakwater")
report = []


def render(i, size, args, mode):
    stem = folder / f"view{i}_{mode}"
    img = stem.with_suffix(".png")
    bench = stem.with_suffix(".json")
    env = dict(os.environ, TIDE_MERGE_SPARSE_CELLS="1" if mode == "sparse" else "0")
    flags = (["--no-shadow-cache", "--no-cull"] if mode == "no-cull" else
             ["--shadow-cache", "--gpu-cull"])
    for item in (img, bench):
        item.unlink(missing_ok=True)
    with stem.with_suffix(".log").open("w") as out:
        sp.run([client, "--map", venue, *args, *flags, "--clean", "--size", size, "--preset",
                "Competitive", "--frames", "5", "--capture", img, "--benchmark", bench],
               stdout=out, stderr=sp.STDOUT, check=True, env=env,
               timeout=float(os.getenv("BW_PROCESS_TIMEOUT", "60")))
    meta = json.loads(bench.read_text())
    assert meta["size"] == list(map(int, size.split("x")))
    assert meta["map"] == venue
    assert meta["textures"] == [10, 10] and meta["texture_errors"] == 0, meta
    cells = meta["cells"]
    if mode != "no-cull" and sum(cells) == 0:
        raise RuntimeError("GPU multi-draw is not active on this adapter")
    return img, cells


def compare(reference, candidate):
    result = sp.run(["compare", "-metric", "AE", reference, candidate, "null:"],
                    text=True, stderr=sp.PIPE)
    if result.returncode not in (0, 1):
        raise RuntimeError(result.stderr)
    return int(result.stderr)


for i, offset in enumerate([None, 54, 217, 436, 628, 810, 1022, 1164, 1320]):
    size = ["961x541", "912x512", "853x480"][i % 3]
    args = ["--range", "--test-play"] if offset is None else ["--tour", str(offset)]
    baseline, _ = render(i, size, args, "no-cull")
    fine, cells = render(i, size, args, "gpu-cull")
    entry = {"cut": offset, "resolution": size, "changed": compare(baseline, fine), "cells": cells}
    if options.sparse:
        combined, merged = render(i, size, args, "sparse")
        assert sum(merged) * 2 < sum(cells), (venue, offset, merged, cells)
        entry.update(sparse=merged, sparse_changed=compare(baseline, combined))
    report.append(entry)
    print(entry, flush=True)
output = "sparse.json" if options.sparse else "result.json"
(folder / output).write_text(json.dumps(report, indent=2))
assert all(not r["changed"] and not r.get("sparse_changed") for r in report), "Pixel mismatch"
