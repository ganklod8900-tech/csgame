"""Launch the actual server and clients with latency and loss emulation."""
from pathlib import Path
import subprocess as sp, socket, time, sys, os, json
root=Path(__file__).resolve().parents[1]
os.chdir(root)
exe='.exe' if os.name=='nt' else ''
binpath=root/'target/release'
def run(hz,count):
    with socket.socket(type=socket.SOCK_DGRAM) as sock:
        sock.bind(('127.0.0.1',0))
        addr='127.0.0.1:'+str(sock.getsockname()[1])
    out=Path('.run')/('network_%s_%s_%d'%(hz,count,time.time_ns()))
    out.mkdir(parents=True)
    replay=out/'server.replay'
    reports=out/'reports.jsonl'
    print(out,flush=True)
    with (out/'server.log').open('w') as log:
        server=sp.Popen([binpath/('breakwater-server'+exe),'--bind',addr,'--buy','1.25','--tickrate',str(hz),'--ticks',str(int(hz*6.4)),'--record',replay,'--reports',reports,'--no-bots','--wait','2'],stdout=log,stderr=sp.STDOUT)
        try:
            deadline=time.time()+8
            while 'server ready' not in (out/'server.log').read_text() and time.time()<deadline:
                if server.poll()!=None:break
                time.sleep(.015)
            result=sp.run([binpath/('field-test'+exe),addr,str(count)],capture_output=True,text=True,timeout=12)
            print(result.stdout,result.stderr,flush=True)
            (out/'clients.log').write_text(result.stdout+result.stderr)
            assert server.wait(timeout=10)==0
            print((out/'server.log').read_text().splitlines()[-1],flush=True)
            result.check_returncode()
            records=reports.read_text().splitlines()
            assert len(records)==1 and json.loads(records[0])['reason']=='integration check'
            sp.run([binpath/('field-test'+exe),'replay='+str(replay)],check=True)
        finally:
            if server.poll() is None:server.terminate();server.wait()
if __name__=='__main__':
    if len(sys.argv)>1:run(int(sys.argv[1]),int(sys.argv[2]))
    else:
        run(64,2)
        run(128,10)
