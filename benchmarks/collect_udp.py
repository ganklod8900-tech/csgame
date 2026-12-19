"""Summarize completed loopback sessions, omitting player names, addresses and reports."""
import argparse
import json
from pathlib import Path
import re


def summarize(run):
    clients = (run/"clients.log").read_text().splitlines()
    if not any("chat=true, reconnect=true, moved=true" in line for line in clients):
        raise ValueError(f"Run incomplete: {run}")
    stats = run/"metrics.json"
    if stats.is_file():
        metrics = json.loads(stats.read_text())
    else:
        # Support archived runs from before the structured metrics option.
        server = (run/"server.log").read_text()
        m = re.search(r"server stopped self.metrics=Metrics \{ (.*) \}", server)
        if not m:
            raise ValueError(f"Missing server report: {run}")
        metrics = {key: json.loads(value) for key, value in
                   (p.split(": ") for p in m.group(1).split(", "))}
    settings = run.name.split("_")
    profiles = [json.loads(line) for line in clients if line.startswith('{"')]
    if len(profiles) != int(settings[2]):
        raise ValueError("Unexpected player count")
    return dict(hz=int(settings[1]), players=len(profiles), started_ns=int(settings[3]),
                server=metrics, clients=profiles)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("runs", type=Path, nargs="+")
    p.add_argument("--out", type=Path, required=True)
    args = p.parse_args()
    rows = [summarize(run) for run in args.runs]
    args.out.parent.mkdir(exist_ok=True, parents=True)
    args.out.write_text(json.dumps(rows, indent=2)+"\n")
