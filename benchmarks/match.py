"""Real-time ten-player objective test. Inspect only loopback traffic from this run.
Run after cargo build --release --workspace. Each half has at least two rounds.
"""
from pathlib import Path
import argparse
import json
import os
import signal
import shutil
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

def check_rounds(metrics, expected, hz):
    """Cross-check server counters against the client consensus and recorded outcomes."""
    assert metrics["tickrate"] == hz and metrics["mode"] == "Relay"
    assert metrics["archived_ticks"] == metrics["archived_rounds"] == 0
    rounds = metrics["rounds"]
    assert len(rounds) == len(expected)
    assert metrics["waiting_ticks"] + metrics["final_ticks"] + sum(r["ticks"] for r in rounds) == metrics["ticks"]
    assert metrics["final_ticks"] > 0
    prev = 0
    for index, (r, result) in enumerate(zip(rounds, expected, strict=True)):
        assert r["match_id"] == 1 and all(r[k] == v for k, v in result.items()), (r,result)
        assert prev < r["first_tick"] <= r["peak_tick"] <= r["last_tick"] <= metrics["ticks"]
        prev = r["last_tick"]
        assert r["ticks"] == sum(r[k+"_ticks"] for k in ["buy","live","armed","end"])
        assert r["ticks"] <= r["last_tick"] - r["first_tick"] + 1
        assert r["buy_ticks"] == round(2.5*hz) and r["end_ticks"] == 2*hz
        assert r["live_ticks"] > 0
        if index == len(rounds) - 1:
            assert r["armed_ticks"] == 0 and r["site"] is None
        else:
            assert r["armed_ticks"] > 0 and r["site"] == index%2
        assert r["received"] > 0 and r["snapshots"] > 0 and r["bytes"] > 0
        assert 0 < r["max_batch"] <= metrics["max_batch"] <= 10
        assert 0 <= r["mean_tick_us"] <= r["max_tick_us"]
        values = [r[k] for k in ("p50_us","p95_us","p99_us")]
        for i, us in enumerate(values):
            if us is None:
                assert r["overflow_samples"] > 0 and all(v is None for v in values[i:])
            else:
                assert us <= r["max_tick_us"] and (i == 0 or values[i-1] <= us)
    for k in ("received","sent","bytes","snapshots","over_budget","late_starts",
              "discarded_ticks","receive_us","simulation_us","replication_us"):
        assert sum(r[k] for r in rounds) <= metrics[k], k


def run(hz,half,out,stall_ms=0,host_bin=None,wine=False,venue="caldera",receive_worker=False):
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
    cfg={"map":venue,"rules":rules,"bots":False,"wait_for_players":10,
         "bind":addr,"stop_after":max_secs*hz}
    if receive_worker:
        cfg["receive_worker"]=True
    conf.write_text(json.dumps(cfg))
    player_env=dict(os.environ,BREAKWATER_ASSETS=str(root/"assets"))
    env=player_env.copy()
    client=binaries/("field-test"+exe)
    server=host_bin.resolve() if host_bin else binaries/("breakwater-server"+exe)
    launch=[server]
    if wine:
        runner=shutil.which('wine64') or shutil.which('wine')
        if not runner:
            raise RuntimeError("Wine is required for --wine")
        if not host_bin:
            server=root/"target/x86_64-pc-windows-gnu/release/breakwater-server.exe"
        launch=[runner, server]
        env["WINEDEBUG"]="-all"
        env["BREAKWATER_ASSETS"]="Z:"+str(root/"assets").replace("/",chr(92))
    log=folder/"server.log"
    stats=folder/"metrics.json"
    flags=sp.CREATE_NEW_PROCESS_GROUP if os.name=="nt" else 0
    with log.open("wb") as fh:
        host=sp.Popen([*launch,"--config",conf.name,"--record",replay.name,"--once","--metrics",stats.name],cwd=folder,env=env,
                      stdout=fh,stderr=sp.STDOUT,creationflags=flags)
        try:
            deadline=time.monotonic()+15
            while "server ready" not in log.read_text():
                if host.poll() is not None or time.monotonic()>deadline:
                    raise RuntimeError(log.read_text()[-1600:])
                time.sleep(.02)
            with (folder/"clients.log").open("wb") as trace, sp.Popen(
                    [client,addr,"--relay"],cwd=folder,env=player_env,stdout=sp.PIPE,stderr=trace) as report:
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
    verified=json.loads(sp.check_output([client,"relay-replay="+str(replay)],cwd=folder,env=player_env))
    metrics=json.loads(stats.read_text())
    assert 0 < metrics["peak_tick"] <= metrics["ticks"] < max_secs*hz
    phases=sum(metrics[k] for k in ("peak_receive_us","peak_simulation_us","peak_replication_us"))
    assert 0 <= metrics["max_tick_us"] - phases <= 2
    assert metrics["cpu_samples"] <= metrics["ticks"]
    assert len(result["rounds"])==rounds and result["rounds"]==verified.pop("rounds")
    assert result["hz"]==hz
    assert sorted(c["slot"] for c in result["clients"])==list(range(10))
    assert metrics["joins"]==11 and metrics["send_errors"]==0
    reader=metrics.get("reader")
    assert bool(reader)==receive_worker, "Reader mode differs from the requested mode"
    if reader:
        assert reader["packets"]==metrics["received"]+reader["overflow"]+reader["pending_at_stop"]
        assert 0 <= reader["pending_at_stop"] <= 128
        assert reader["oversized"]==0
        assert 0 <= reader["max_queue_wait_us"] <= reader["queue_wait_us"]
        print(f'UDP reader: {reader["overflow"]} dropped, '
              f'{reader["queue_wait_us"]/metrics["received"]:.1f} us mean residence, '
              f'{reader["max_queue_wait_us"]} us max',flush=True)
    if "rounds" in metrics:
        check_rounds(metrics,result["rounds"],hz)
        print("Validated every server round against all 10 clients and the replay",flush=True)
    result.update(venue=venue,server=metrics,replay=verified,rules=rules,host="Win64/Wine" if wine else os.name)
    data=json.dumps(result,indent=2)+"\n"
    (folder/"summary.json").write_text(data)
    if out:
        out.parent.mkdir(exist_ok=True,parents=True)
        out.write_text(data)
    print(result["rounds"],verified,flush=True)
    print(f'{hz} Hz, {metrics["actual_hz"]:.2f} measured, {result["seconds"]:.1f}s, {metrics["joins"]} joins, {metrics["rejected"]} rejected')

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--map",choices=("caldera","fjell"),default="caldera")
    p.add_argument("--hz",type=int,default=128,choices=[64,128])
    p.add_argument("--half",type=int,default=2,choices=range(2,13))
    p.add_argument("--out",type=Path)
    p.add_argument("--wine",action="store_true",help="Run the Windows server under Wine with ten native clients")
    p.add_argument("--server",type=Path,help="Path to an alternate local server binary")
    p.add_argument("--receive-worker",action="store_true",help="Enable and verify the bounded UDP reader")
    p.add_argument("--stall-ms",type=int,default=0,help="Suspend this host process during the first live round (POSIX, 0–500 ms)")
    args=p.parse_args()
    if not 0<=args.stall_ms<=500 or (args.stall_ms and os.name!="posix"):
        p.error("--stall-ms requires POSIX and a duration from 0 to 500 ms")
    if args.wine and (os.name!="posix" or args.stall_ms):
        p.error("--wine requires POSIX and cannot suspend the Wine launcher")
    run(args.hz,args.half,args.out,args.stall_ms,args.server,args.wine,args.map,args.receive_worker)
