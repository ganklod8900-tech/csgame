"""Verify resumable export with real frames from the packaged replay."""
from pathlib import Path
from tempfile import TemporaryDirectory
from subprocess import run, PIPE, STDOUT
from hashlib import sha256
import json
import os
import sys

root=Path(__file__).resolve().parents[1]
with TemporaryDirectory(prefix="tide-cuts-") as tmp:
    folder=Path(tmp)
    sequence=folder/"shots.json"
    work=folder/"cache"
    cuts=[
        {"seek":4.1,"frames":5,"camera":"player","pov":1},
        {"seek":7.75,"frames":3,"camera":"map"},
    ]
    def invoke(name, expected=None):
        sequence.write_text(json.dumps(cuts))
        p=run([sys.executable,root/"tools/render_sequence.py",root/"replays/caldera.replay",
               sequence,folder/name,"--work",work,"--size","642x360","--preset","Low","--trace",
               "--fps","24"],cwd=folder,stdout=PIPE,stderr=STDOUT, text=True)
        if expected:
            assert p.returncode and expected in p.stdout, p.stdout[-1600:]
        else:
            assert p.returncode==0, p.stdout[-1600:]
        return p.stdout
    def fingerprint(name):
        return sha256((folder/name).read_bytes()).hexdigest()
    log=invoke("one.mp4")
    assert log.count("recorded view")==8 and "16000 samples per channel" in log
    files=sorted(work.rglob("*.mov"))
    assert len(files)==2
    before={p:p.stat().st_mtime_ns for p in files}
    log=invoke("two.mp4")
    assert log.count("verified cache")==2 and "rendering" not in log
    assert fingerprint("one.mp4")==fingerprint("two.mp4")
    saved=fingerprint("two.mp4")
    invoke("two.mp4","Choose a new .mp4")
    assert fingerprint("two.mp4")==saved
    cuts[1]={"seek":1.0,"frames":2,"camera":"follow","pov":2}
    log=invoke("three.mp4")
    assert log.count("verified cache")==1 and log.count("recorded view")==2
    assert "14000 samples per channel" in log
    assert all(p.stat().st_mtime_ns == t for p,t in before.items())
    assert len(list(work.rglob("*.mov")))==3
    assert not any(work.rglob("*.raw"))
    print("PASS 8 frames at 24 fps, precise audio, byte-identical resume, one changed cut, no overwrite")
