"""Compare two instrumented local servers using real 5v5 matches in ABBA order.

Each participant sends standard player commands. No probes outside loopback.
Both builds must include the per-round counters. Keep the same client executable.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from statistics import median
from subprocess import run
import sys

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def summarize(rows):
    result = {}
    for role in ("reference", "candidate"):
        chosen = [r for r in rows if r["build"] == role]
        result[role] = {field: median([r[field] for r in chosen])
                        for field in ("p50_us","p95_us","p99_us","mean_tick_us","actual_hz",
                                      "over_budget","late_starts","discarded_ticks",
                                      "replication_per_tick_us","cpu_per_tick_us",
                                      "max_batch","states_per_second")}
    return result


def measure(args, hz, idx, role, digests):
    exe = getattr(args, role)
    path = args.out / f"{hz}-{idx}-{role}.json"
    assert digest(exe) == digests[role] and digest(args.client) == digests["client"]
    print(f"Run {idx}/4 · {hz} Hz · {role}", flush=True)
    cmd = [sys.executable, "-u", ROOT/"benchmarks/match.py", "--hz", str(hz),
           "--half", str(args.half), "--server", exe, "--out", path]
    if args.wine:
        cmd.append("--wine")
    run(cmd, cwd=ROOT, check=True)
    data = json.loads(path.read_bytes())
    m = data["server"]
    assert m["cpu_samples"] == m["ticks"]
    assert m["send_errors"] == 0
    # Ten clients, one resume, no change to the number of snapshots per second.
    assert m["max_batch"] == (10 if role == "reference" else (5 if hz == 64 else 3))
    assert all(r["max_batch"] == m["max_batch"] for r in m["rounds"])
    # Count only simulation steps with all ten active players. During the
    # final score hold the clients disconnect before the server exits.
    rate = sum(r["snapshots"] for r in m["rounds"]) * hz / (10 * sum(r["ticks"] for r in m["rounds"]))
    assert abs(rate-32) <= .1, rate
    for r in m["rounds"]:
        # A partial interval at a phase boundary can shift the total by one
        # snapshot per player. A reconnect can split this into two intervals.
        assert abs(r["snapshots"] - 10*r["ticks"]*32/hz) <= 20, r
    sample = {k:m[k] for k in ("ticks","p50_us","p95_us","p99_us","max_tick_us","mean_tick_us",
              "actual_hz","over_budget","late_starts","discarded_ticks","max_batch","snapshots","rejected")}
    sample.update(build=role, file=path.name, sha256=digest(path),
                  replication_per_tick_us=m["replication_us"]/m["ticks"],
                  cpu_per_tick_us=m["thread_cpu_us"]/m["ticks"], states_per_second=rate)
    return sample, data["rounds"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--wine", action="store_true")
    parser.add_argument("--half", type=int, default=2, choices=range(2,13))
    parser.add_argument("--hz", choices=(64,128), type=int, nargs="+", default=[128,64])
    parser.add_argument("--out", required=True, type=Path, help="New folder for anonymized reports")
    args = parser.parse_args()
    args.client = ROOT/"target/release"/("field-test.exe" if sys.platform=="win32" else "field-test")
    args.reference, args.candidate, args.out = (p.resolve() for p in (args.reference, args.candidate, args.out))
    if len(set(args.hz)) != len(args.hz):
        parser.error("Use each rate once")
    digests = {k:digest(getattr(args,k)) for k in ("reference","candidate","client")}
    if digests["reference"] == digests["candidate"]:
        parser.error("Supply distinct reference and candidate builds")
    args.out.mkdir(parents=True, exist_ok=False)
    output = {"host":"Win64/Wine" if args.wine else sys.platform, "half":args.half,
              "sha256":digests, "runs":{}, "medians":{}}
    for hz in args.hz:
        order = ("reference","candidate","candidate","reference")
        rows = output["runs"][hz] = []
        consensus = None
        for idx, role in enumerate(order,1):
            sample, outcomes = measure(args, hz, idx, role, digests)
            if consensus is None:
                consensus = outcomes
            assert outcomes == consensus
            rows.append(sample)
        output["medians"][hz] = summarize(rows)
        (args.out/"summary.json").write_text(json.dumps(output,indent=2)+"\n")
        print(hz, output["medians"][hz],flush=True)


if __name__=="__main__":
    main()
