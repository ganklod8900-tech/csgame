"""Run independent native-size renderer configurations with verifiable raw timings."""
from pathlib import Path
import os, json, subprocess, argparse, statistics, math, platform
root=Path(__file__).resolve().parents[1]
cli=argparse.ArgumentParser()
cli.add_argument('--client',type=Path,default=root/('target/release/breakwater.exe' if os.name=='nt' else 'target/release/breakwater'))
cli.add_argument('--size',default='1920x1080')
cli.add_argument('--frames',type=int,default=1440,help='Measured frames, excluding warmup (max 2400)')
cli.add_argument('--warmup',type=int,default=12)
cli.add_argument('--tour',action='store_true',help='Move camera along Caldera track')
cli.add_argument('--preset',default='Competitive')
cli.add_argument('--out',type=Path,default=root/'.run/render')
cli.add_argument('--all',action='store_true',help='Compare baseline, shadows, visibility and both')
opts=cli.parse_args()
assert 1<=opts.frames<=2400
directory=opts.out.resolve()
directory.mkdir(parents=True,exist_ok=True)
client=opts.client.resolve()
conf=[('baseline',False,False),('shadows',False,True),('visibility',True,False),('both',True,True)] if opts.all else [('preset',None,None)]
env=os.environ.copy()
env['BREAKWATER_ASSETS']=str(root/'assets')
for lab,cull,cache in conf:
    cmd=[client,'--frames',str(opts.frames+opts.warmup),'--warmup',str(opts.warmup),
         '--size',opts.size,'--preset',opts.preset,'--benchmark',lab+'.json','--clean']
    cmd+=['--tour','0'] if opts.tour else ['--range']
    if cull is not None:
        cmd+=['--gpu-cull' if cull else '--no-cull','--shadow-cache' if cache else '--no-shadow-cache']
    with (directory/(lab+'.log')).open('w') as log:
        subprocess.run(cmd,cwd=directory,env=env,stdout=log,stderr=subprocess.STDOUT,check=True)
    data=json.loads((directory/(lab+'.json')).read_text())
    assert data['size']==[int(i) for i in opts.size.split('x')]
    report=data['report']
    times=sorted([s['frame'] for s in data['samples_ms']],reverse=True)
    assert report['frames']==len(times)==opts.frames
    assert math.isclose(1000/statistics.mean(times),report['fps'],rel_tol=0.0001)
    for key,n in [('low_1',100),('low_01',1000)]:
        if len(times)<n:
            assert report[key] is None
        else:
            assert math.isclose(1000/statistics.mean(times[:math.ceil(len(times)/n)]),report[key],rel_tol=.0001)
    print(lab,data['adapter'],data['cells'],report,flush=True)
