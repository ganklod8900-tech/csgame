"""Launch the actual server and clients with latency and loss emulation."""
from pathlib import Path
import subprocess as sp, socket, time, sys, os, json
root=Path(__file__).resolve().parents[1]
os.chdir(root)
exe='.exe' if os.name=='nt' else ''
binpath=root/'target/release'
def run(hz,count,*,host=None,client=None,seconds=6.4,voice=False):
    host=host or [binpath/('breakwater-server'+exe)]
    client=client or [binpath/('field-test'+exe)]
    with socket.socket(type=socket.SOCK_DGRAM) as sock:
        sock.bind(('127.0.0.1',0))
        addr='127.0.0.1:'+str(sock.getsockname()[1])
    out=Path('.run')/('network_%s_%s_%d'%(hz,count,time.time_ns()))
    out.mkdir(parents=True)
    replay=out/'server.replay'
    reports=out/'reports.jsonl'
    print(out,flush=True)
    with (out/'server.log').open('w') as log:
        server=sp.Popen([*host,'--bind',addr,'--buy','1.25','--tickrate',str(hz),'--ticks',str(int(hz*seconds)),'--record',replay,'--metrics',out/'metrics.json','--reports',reports,'--no-bots','--wait','2'],stdout=log,stderr=sp.STDOUT)
        try:
            deadline=time.monotonic()+30
            while 'server ready' not in (out/'server.log').read_text() and time.monotonic()<deadline:
                if server.poll() is not None:break
                time.sleep(.015)
            if 'server ready' not in (out/'server.log').read_text():
                raise RuntimeError((out/'server.log').read_text()[-1400:])
            result=sp.run([*client,addr,str(count),*(['--radio'] if voice else [])],capture_output=True,text=True,timeout=18)
            print(result.stdout,result.stderr,flush=True)
            (out/'clients.log').write_text(result.stdout+result.stderr)
            try:
                rc=server.wait(timeout=30)
            except sp.TimeoutExpired:
                print((out/'server.log').read_text()[-900:],file=sys.stderr)
                result.check_returncode()
                raise
            print((out/'server.log').read_text().splitlines()[-1],flush=True)
            if rc:
                raise RuntimeError((out/'server.log').read_text()[-1200:])
            result.check_returncode()
            metrics=json.loads((out/'metrics.json').read_text())
            assert metrics['ticks']==int(hz*seconds) and metrics['joins']>=count
            records=reports.read_text().splitlines()
            assert len(records)==1 and json.loads(records[0])['reason']=='integration check'
            sp.run([*client,'replay='+str(replay)],check=True)
        finally:
            if server.poll() is None:server.terminate();server.wait()
if __name__=='__main__':
    if sys.argv[1:]==['--radio']:
        run(64,4,voice=True)
        run(128,10,voice=True)
    elif len(sys.argv)>1:run(int(sys.argv[1]),int(sys.argv[2]),voice='--radio' in sys.argv)
    else:
        run(64,2)
        run(128,10)
