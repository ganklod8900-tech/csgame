"""Render identical views in both paths, with partial boundary tiles and a variety of views."""
import argparse
import json
from pathlib import Path
import os
import subprocess as sp
root=Path(__file__).resolve().parents[1]
os.chdir(root)
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--map",choices=["caldera","fjell"],default="caldera")
venue=parser.parse_args().map
folder=Path(".run/visibility")/venue
folder.mkdir(exist_ok=True,parents=True)
client=os.getenv('BW_CLIENT','target/release/breakwater')
report=[]
for i,offset in enumerate([None,54,217,436,628,810,1022,1164,1320]):
    size=['961x541','912x512','853x480'][i%3]
    args=['--range','--test-play'] if offset is None else ['--tour',str(offset)]
    imgs=[]
    for mode in ('no-cull','gpu-cull'):
        stem=folder/f"view{i}_{mode}"
        img=stem.with_suffix('.png')
        bench=stem.with_suffix('.json')
        with stem.with_suffix('.log').open('w') as out:
            cache="--shadow-cache" if mode=="gpu-cull" else "--no-shadow-cache"
            sp.run([client,'--map',venue,*args,cache,'--'+mode,'--clean','--size',size,'--preset','Competitive',
                    '--frames','5','--capture',img,'--benchmark',bench],
                    stderr=sp.STDOUT,stdout=out,check=True,timeout=float(os.getenv('BW_PROCESS_TIMEOUT','60')))
        meta=json.loads(bench.read_text())
        assert meta['size']==list(map(int,size.split('x')))
        assert meta['map']==venue
        assert meta['textures']==[10,10] and meta['texture_errors']==0,meta
        cells=meta['cells']
        if mode=='gpu-cull' and sum(cells)==0:
            raise RuntimeError("GPU multi-draw is not active on this adapter")
        imgs.append(img)
    # Compare pixels without generating or re-encoding any images.
    result=sp.run(['compare','-metric','AE',*imgs,'null:'],text=True,stderr=sp.PIPE)
    if result.returncode not in (0,1):
        raise RuntimeError(result.stderr)
    changed=int(result.stderr)
    report.append({'cut':offset,'resolution':size,'changed':changed,'cells':cells})
    print(report[-1],flush=True)
(folder/'result.json').write_text(json.dumps(report,indent=2))
assert max(r['changed'] for r in report)==0, 'Pixel mismatch, inspect both renders'
