"""Exercise both Windows loopback launchers from a fresh server-only ZIP.

Use python tests/windows_server.py on Windows, or add --wine on a development host.
UDP 29370 must be free. All settings and output stay in the temporary copy.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1]
name = "Breakwater-win64-server"


def check(folder, prefix):
    # Only change the private test copy. Real launchers use the shipping
    # server.json and must terminate cleanly as soon as stop_after is reached.
    config = folder / "assets/config/server.json"
    settings = json.loads(config.read_bytes())
    settings.update(stop_after=96, wait_for_players=0)
    config.write_text(json.dumps(settings), encoding="utf-8")
    env = dict(os.environ, NO_COLOR='1')
    env.pop("BREAKWATER_ASSETS", None)
    previous = {}
    for launcher, venue, game_id in [
        ("LocalServer.cmd", "caldera", "e55fea1c"),
        ("FjellServer.cmd", "fjell", "5748aad1"),
        ("FjellServer.cmd", "fjell", "5748aad1"),
    ]:
        command = [*prefix, "cmd.exe", "/d", "/c", launcher]
        result = subprocess.run(command, cwd=folder, env=env, input=b"\r\n",
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                timeout=150)
        output = result.stdout.decode(errors="replace")
        assert result.returncode == 0, output[-1500:]
        assert "server ready listen=127.0.0.1:29370" in output, output[-1500:]
        assert f"content={int(game_id, 16)}" in output, output[-1500:]
        reports = set((folder / "user/checks").glob("*.json"))
        assert len(reports) == len(previous) + 1, output[-1500:]
        for path, content in previous.items():
            assert path.read_bytes() == content
        new, = reports.difference(previous)
        assert new.name.startswith(venue + "-") and new.name in output
        previous[new] = new.read_bytes()
        metrics = json.loads(previous[new])
        assert metrics["ticks"] == 96 and metrics["send_errors"] == 0
        assert metrics["joins"] == 0 and not list(folder.rglob("*.replay"))
        print("PASS", launcher, game_id, new.name, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wine", action="store_true")
    args = parser.parse_args()
    runner = []
    if args.wine:
        wine = shutil.which("wine64") or shutil.which("wine")
        if not wine:
            parser.error("Install Wine or run on Windows")
        runner.append(wine)
    elif os.name != "nt":
        parser.error("Use --wine to run the Windows package on Linux")
    archive = root / "dist" / (name + ".zip")
    digest = archive.with_suffix(".zip.sha256").read_text().split()[0]
    assert hashlib.sha256(archive.read_bytes()).hexdigest() == digest
    with tempfile.TemporaryDirectory(prefix="Tide LAN ") as tmp:
        with ZipFile(archive) as source:
            for path in source.namelist():
                assert path.startswith(name + "/") and ".." not in Path(path).parts
            source.extractall(tmp)
        check(Path(tmp) / name, runner)


if __name__ == "__main__":
    main()
