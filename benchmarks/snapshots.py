"""Time the same 10-player observer states on one or two release builds.
With --reference, compare all serialized states byte-for-byte before timing
the runs, then alternate process order. Both builds must read the same data.
"""
import argparse
import filecmp
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
binary = root / "target/release" / ("snapshot-cost.exe" if os.name == "nt" else "snapshot-cost")
phases = ("capture_us", "packing_us", "combined_us")
counts = ("hz", "frames", "snapshots", "full_bytes", "delta_bytes")


def execute(executable, record, dump=None, *, wine=None):
    def path(value):
        value = value.resolve()
        return "Z:" + str(value).replace("/", "\\") if wine else value

    args = [executable.resolve(), path(record)]
    if dump:
        args.append(path(dump))
    if wine:
        args.insert(0, wine)
    env = dict(os.environ, BREAKWATER_ASSETS=str(path(root / "assets")))
    return json.loads(subprocess.check_output(args, cwd=root, env=env))


def case(record, builds, repeats, wine=None):
    # Do one unmeasured warmup per build. File writes never run during timing.
    with tempfile.TemporaryDirectory(prefix="tide-states-") as tmp:
        totals = None
        previous = None
        for key, exe in builds:
            dump = Path(tmp) / key if len(builds) > 1 else None
            result = execute(exe, record, dump, wine=wine)
            current = {k: result[k] for k in counts}
            if dump and dump.stat().st_size != current["full_bytes"] + 4 * current["snapshots"]:
                raise RuntimeError(f"Incomplete state dump from {key} in {record}")
            if totals is not None:
                if totals != current or not filecmp.cmp(previous, dump, shallow=False):
                    raise RuntimeError(f"Serialized states or counts differ in {record}")
            totals = current
            previous = dump
    runs = {key: [] for key, _ in builds}
    for i in range(repeats):
        for key, exe in (builds if i % 2 == 0 else reversed(builds)):
            result = execute(exe, record, wine=wine)
            if any(result[k] != totals[k] for k in counts):
                raise RuntimeError(f"Non-repeatable output from {key}")
            runs[key].append({k: result[k] for k in phases})
    medians = {
        key: {
            phase: {
                stat: median(r[phase][stat] for r in series)
                for stat in series[0][phase]
            } for phase in phases
        } for key, series in runs.items()
    }
    return dict(record=record.name, runtime="wine" if wine else os.name,
                **totals, compared_bytes=len(builds) > 1, runs=runs, medians=medians)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("records", type=Path, nargs="+")
    parser.add_argument("--reference", type=Path)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--wine", action="store_true",
                        help="Run both Win64 builds through Wine on a host with a Z: mapping")
    parser.add_argument("--runs", type=int, default=6, choices=range(1, 31))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    wine = None
    if args.wine:
        wine = shutil.which("wine64") or shutil.which("wine")
        if not wine:
            parser.error("--wine needs Wine")
    default = root / "target/x86_64-pc-windows-gnu/release/snapshot-cost.exe" if wine else binary
    builds = [("candidate", args.candidate or default)]
    if args.reference:
        builds.insert(0, ("reference", args.reference))
    report = []
    for record in args.records:
        result = case(record, builds, args.runs, wine)
        print(result["hz"], "Hz,", result["snapshots"], "snapshots,", result["medians"], flush=True)
        report.append(result)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
