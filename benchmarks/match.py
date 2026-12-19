"""Real-time ten-player objective test. Inspect only loopback traffic from this run.
Run after cargo build --release --workspace. Each half has at least two rounds.
"""
from pathlib import Path
import argparse
import json
import os
import re
import signal
import socket
import subprocess as sp
import time

root=Path(__file__).resolve().parents[1]
exe=".exe" if os.name=="nt" else ""
binaries=root/"target/release"

def run(hz,half,out):
    rounds=half*2
    with socket.socket(type=socket.SOCK_DGRAM) as s:
        s.bind(("127.0.0.1",0))
        addr="127.0.0.1:"+str(s.getsockname()[1])
    folder=root/".run"/f"relay_{hz}_{time.time_ns()}"
    folder.mkdir(parents=True)
    print(folder.relative_to(root),flush=True)
    conf=folder/"settings.json"
    replay=folder/"record.replay"
    rules={"mode":"Relay","half":half,"buy":2.5,"live":18.,"fuse":6.,"intermission":2.,
           "hz":hz,"plant":1.,"disarm":2.}
    max_secs=30+rounds*30
    conf.write_text(json.dumps({"rules":rules,"bots":False,"wait_for_players":10,
                                "bind":addr,"stop_after":max_secs*hz}))
    env=dict(os.environ,BREAKWATER_ASSETS=str(root/"assets"))
    client=binaries/("field-test"+exe)
    server=binaries/("breakwater-server"+exe)
    log=folder/"server.log"
    flags=sp.CREATE_NEW_PROCESS_GROUP if os.name=="nt" else 0
    with log.open("wb") as fh:
        host=sp.Popen([server,"--config",conf,"--record",replay],cwd=folder,env=env,
                      stdout=fh,stderr=sp.STDOUT,creationflags=flags)
        try:
            deadline=time.monotonic()+15
            while "server ready" not in log.read_text():
                if host.poll() is not None or time.monotonic()>deadline:
                    raise RuntimeError(log.read_text()[-1600:])
                time.sleep(.02)
            with (folder/"clients.log").open("wb") as trace:
                report=sp.run([client,addr,"--relay"],cwd=folder,env=env,timeout=max_secs*1.4,
                              stdout=sp.PIPE,stderr=trace)
            if report.returncode:
                raise RuntimeError((folder/"clients.log").read_text()[-1700:])
            result=json.loads(report.stdout)
            # Let the server flush the final frame and emit its aggregate metrics.
            if os.name!="nt":
                host.send_signal(signal.SIGINT)
            assert host.wait(timeout=max_secs+10 if os.name=="nt" else 10)==0
        finally:
            if host.poll() is None:
                host.terminate()
                host.wait(timeout=10)
    verified=json.loads(sp.check_output([client,"relay-replay="+str(replay)],cwd=folder,env=env))
    m=re.search(r"server stopped self.metrics=Metrics \{ (.*) \}",log.read_text())
    assert m,log.read_text()[-700:]
    metrics={k:json.loads(v) for k,v in (item.split(": ") for item in m.group(1).split(", "))}
    assert len(result["rounds"])==rounds and result["rounds"]==verified.pop("rounds")
    assert result["hz"]==hz
    assert sorted(c["slot"] for c in result["clients"])==list(range(10))
    assert metrics["joins"]==11 and metrics["send_errors"]==0
    result.update(server=metrics,replay=verified,rules=rules)
    data=json.dumps(result,indent=2)+"\n"
    (folder/"summary.json").write_text(data)
    if out:
        out.parent.mkdir(exist_ok=True,parents=True)
        out.write_text(data)
    print(result["rounds"],verified,flush=True)
    print(f'{hz} Hz, {metrics["actual_hz"]:.2f} measured, {result["seconds"]:.1f}s, {metrics["joins"]} joins, {metrics["rejected"]} rejected')

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--hz",type=int,default=128,choices=[64,128])
    p.add_argument("--half",type=int,default=2,choices=range(2,13))
    p.add_argument("--out",type=Path)
    args=p.parse_args()
    run(args.hz,args.half,args.out)
