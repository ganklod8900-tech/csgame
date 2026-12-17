"""Validate a bad then good export while the actual game is rendering.
The source assets are never edited. Run from the root after a release build.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

with tempfile.TemporaryDirectory() as tmp:
    copy=Path(tmp)/'assets'
    shutil.copytree('assets',copy)
    logs=Path(tmp)/'reload.log'
    app=Path('target/release/breakwater'+('.exe' if os.name=='nt' else '')).resolve()
    with logs.open('w') as output:
        p=sp.Popen([str(app),'--range','--size','800x450','--preset','Competitive'],
                   env={**os.environ,'BREAKWATER_ASSETS':str(copy),'RUST_LOG':'info'},
                   stdout=output,stderr=sp.STDOUT,cwd=tmp)
        def expect(key):
            end=time.monotonic()+75
            while p.poll() is None and time.monotonic()<end:
                if key in logs.read_text(errors='ignore'):
                    return
                time.sleep(.15)
            raise RuntimeError('No event '+key+' '+logs.read_text(errors='ignore')[-1500:])
        try:
            expect('GPU selected')
            time.sleep(2.1)
            config=copy/'config/weapons/aster.json'
            data=json.loads(config.read_text())
            config.write_text('{"invalid": 1}')
            expect('asset update rejected')
            data['clip']=17
            config.write_text(json.dumps(data))
            expect('reloaded map, equipment, hitboxes and effects')
            shutil.copyfile('assets/models/rift.glb',copy/'models/rift.glb')
            expect('updated mesh')
            assert p.poll() is None
            print('hot swap verified: rejected invalid rules, applied corrected rules, uploaded GLB')
        finally:
            p.terminate()
            p.wait(timeout=10)
