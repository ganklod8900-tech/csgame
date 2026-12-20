"""Real-time ten-player objective test. Inspect only loopback traffic from this run.
Run after cargo build --release --workspace. Each half has at least two rounds.
"""
from pathlib import Path
import argparse
import json
import os
import signal
import socket
import subprocess as sp
import time

root=Path(__file__).resolve().parents[1]
exe=".exe" if os.name=="nt" else ""
binaries=root/"target/release"

def interrupt_host(host, players, trace, milliseconds):
    """Pause only our loopback host. The ten real input clocks keep running."""
    deadline=time.monotonic()+15
    while "round 1, Live" not in trace.read_text():
        if players.poll() is not None or host.poll() is not None or time.monotonic()>deadline:
            raise RuntimeError("Could not reach Live phase before the pause")
        time.sleep(.01)
    host.send_signal(signal.SIGSTOP)
    try:
        _, status=os.waitpid(host.pid,os.WUNTRACED)
        if not os.WIFSTOPPED(status):
            raise RuntimeError("Test host exited instead of suspending")
        start=time.monotonic()
        time.sleep(milliseconds/1000)
    finally:
        host.send_signal(signal.SIGCONT)
    return (time.monotonic()-start)*1000

def run(hz,half,out,stall_ms=0,host_bin=None):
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
    server=host_bin.resolve() if host_bin else binaries/("breakwater-server"+exe)
    log=folder/"server.log"
    stats=folder/"metrics.json"
    flags=sp.CREATE_NEW_PROCESS_GROUP if os.name=="nt" else 0
    with log.open("wb") as fh:
        host=sp.Popen([server,"--config",conf,"--record",replay,"--once","--metrics",stats],cwd=folder,env=env,
                      stdout=fh,stderr=sp.STDOUT,creationflags=flags)
        try:
            deadline=time.monotonic()+15
            while "server ready" not in log.read_text():
                if host.poll() is not None or time.monotonic()>deadline:
                    raise RuntimeError(log.read_text()[-1600:])
                time.sleep(.02)
            with (folder/"clients.log").open("wb") as trace, sp.Popen(
                    [client,addr,"--relay"],cwd=folder,env=env,stdout=sp.PIPE,stderr=trace) as report:
                try:
                    if stall_ms:
                        elapsed=interrupt_host(host,report,folder/"clients.log",stall_ms)
                    payload,_=report.communicate(timeout=max_secs*1.4)
                finally:
                    if report.poll() is None:
                        report.kill()
            if report.returncode:
                raise RuntimeError((folder/"clients.log").read_text()[-1700:])
            result=json.loads(payload)
            if stall_ms:
                result["suspension"]={"requested_ms":stall_ms,"observed_ms":elapsed}
            if host.wait(timeout=12) != 0:
                raise RuntimeError(log.read_text()[-1600:])
        finally:
            if host.poll() is None:
                host.terminate()
                host.wait(timeout=10)
    verified=json.loads(sp.check_output([client,"relay-replay="+str(replay)],cwd=folder,env=env))
    metrics=json.loads(stats.read_text())
    assert 0 < metrics["peak_tick"] <= metrics["ticks"] < max_secs*hz
    phases=sum(metrics[k] for k in ("peak_receive_us","peak_simulation_us","peak_replication_us"))
    assert 0 <= metrics["max_tick_us"] - phases <= 2
    assert metrics["cpu_samples"] <= metrics["ticks"]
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
    p.add_argument("--server",type=Path,help="Path to an alternate local server binary")
    p.add_argument("--stall-ms",type=int,default=0,help="Suspend this host process during the first live round (POSIX, 0–500 ms)")
    args=p.parse_args()
    if not 0<=args.stall_ms<=500 or (args.stall_ms and os.name!="posix"):
        p.error("--stall-ms requires POSIX and a duration from 0 to 500 ms")
    run(args.hz,args.half,args.out,args.stall_ms,args.server)
