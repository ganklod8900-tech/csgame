"""Time the same 10-player observer states on one or two release builds.
With --reference, compare all serialized states byte-for-byte before timing
the runs, then alternate process order. Both builds must read the same data.
"""
import argparse
import filecmp
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
binary = root / "target/release" / ("snapshot-cost.exe" if os.name == "nt" else "snapshot-cost")
phases = ("capture_us", "packing_us", "combined_us")
counts = ("hz", "frames", "snapshots", "full_bytes", "delta_bytes")


def execute(executable, record, dump=None):
    args = [executable.resolve(), record.resolve()]
    if dump:
        args.append(dump)
    return json.loads(subprocess.check_output(args, cwd=root))


def case(record, builds, repeats):
    # Do one unmeasured warmup per build. File writes never run during timing.
    with tempfile.TemporaryDirectory(prefix="tide-states-") as tmp:
        totals = None
        previous = None
        for key, exe in builds:
            dump = Path(tmp) / key if len(builds) > 1 else None
            result = execute(exe, record, dump)
            current = {k: result[k] for k in counts}
            if totals is not None:
                if totals != current or not filecmp.cmp(previous, dump, shallow=False):
                    raise RuntimeError(f"Serialized states or counts differ in {record}")
            totals = current
            previous = dump
    runs = {key: [] for key, _ in builds}
    for i in range(repeats):
        for key, exe in (builds if i % 2 == 0 else reversed(builds)):
            result = execute(exe, record)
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
    return dict(**totals, compared_bytes=len(builds) > 1, runs=runs, medians=medians)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("records", type=Path, nargs="+")
    parser.add_argument("--reference", type=Path)
    parser.add_argument("--candidate", type=Path, default=binary)
    parser.add_argument("--runs", type=int, default=6, choices=range(1, 31))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    builds = [("candidate", args.candidate)]
    if args.reference:
        builds.insert(0, ("reference", args.reference))
    report = []
    for record in args.records:
        result = case(record, builds, args.runs)
        print(result["hz"], "Hz,", result["snapshots"], "snapshots,", result["medians"], flush=True)
        report.append(result)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
