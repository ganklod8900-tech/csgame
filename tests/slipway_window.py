"""Run the released winit client on an isolated X display with its own user folder."""
from argparse import ArgumentParser
import json
from pathlib import Path
import os
import subprocess as sp
import time
import tempfile

root=Path(__file__).resolve().parents[1]
p=ArgumentParser(description=__doc__)
p.add_argument("--exe",type=Path,default=root/"target/release/breakwater")
p.add_argument("--size",default="640x360")
p.add_argument("--preset",default="Competitive")
p.add_argument("--timeout",type=int,default=900)
args=p.parse_args()
out=root/".run"/"trial-window"
out.mkdir(parents=True,exist_ok=True)
log=out/"session.log"

def x(*argv):
    return sp.check_output(["xdotool",*map(str,argv)],text=True).strip()

def wait_for(label,n=1):
    limit=time.monotonic()+args.timeout
    while time.monotonic()<limit and proc.poll() is None:
        raw=log.read_text(errors="replace")
        if raw.count(label)>=n:
            print(label,n,flush=True)
            return raw
        time.sleep(.06)
    raise AssertionError((label,n,log.read_text(errors="replace")[-1700:]))

def grab(name):
    sp.run(["import","-window",win,out/(name+".png")],check=True,timeout=60)

with tempfile.TemporaryDirectory(prefix="tide-slipway-window-") as temp:
    home=Path(temp)
    args.exe=args.exe.resolve()
    env=dict(os.environ,BREAKWATER_ASSETS=str(root/"assets"))
    x("mousemove",300,176)
    with log.open("w") as trace:
        proc=sp.Popen([args.exe,"--size",args.size,"--drill","snap","--preset",args.preset,
                       "--trace-input"],cwd=home,env=env,stdout=trace,stderr=sp.STDOUT)
        try:
            wait_for("GPU selected")
            win=x("search","--pid",proc.pid,"--name","BREAKWATER").splitlines()[-1]
            x("windowfocus",win)
            wait_for("started Slipway")
            if "page=Pause" in log.read_text():
                x("key","Escape")
                wait_for("page=Play")
            wait_for("stage=Open cue=1 lane=3 ")
            x("click","1")
            trace_before=wait_for("stage=Drop cue=1 ")
            assert "verdict=Some(Head)" in trace_before and "shots=1 " in trace_before,trace_before[-800:]
            x("key","Escape")
            n=trace_before.count("page=Pause")+1
            paused=wait_for("page=Pause",n)
            active=paused.count("page=Play")
            x("key","b")
            time.sleep(1)
            grab("pause")
            x("key","Escape")
            wait_for("page=Play",active+1)
            wait_for("stage=Open cue=2 ")
            time.sleep(.4)
            grab("open")
            data=wait_for("page=Results")
            assert "page=Arsenal" not in data
            assert data.count("stage=Open ")==data.count("stage=Drop ")==15
            assert data.count("verdict=Some(Timeout) shots=1 ")>=14
            scores=home/"user/slipway.json"
            entries=json.loads(scores.read_text())["best"]
            assert 100<=entries[0][0]<=200 and sum(map(sum,entries))==entries[0][0]
            time.sleep(1.7)
            grab("result")
            x("key","Return")
            wait_for("restarted Slipway")
            ready=wait_for("stage=Open cue=1 lane=3 ",2)
            assert "shots=0 points=0" in ready.split("restarted Slipway")[-1]
            x("key","Escape")
            wait_for("page=Pause",n+1)
            assert proc.poll() is None
            print("PASS input, one headshot, pause, no arsenal, 15 cues, personal best, fresh attempt",flush=True)
        finally:
            proc.terminate()
            proc.wait(timeout=45)
