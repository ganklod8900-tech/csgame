"""Validate a bad then good export while the actual game is rendering.
The source assets are never edited. Run from the root after a release build.
"""
import json
import os
import re
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

with tempfile.TemporaryDirectory() as tmp:
    copy=Path(tmp)/'assets'
    shutil.copytree('assets',copy)
    shader=Path(tmp)/'shaders'
    shutil.copytree('shaders',shader)
    logs=Path(tmp)/'reload.log'
    app=Path('target/release/breakwater'+('.exe' if os.name=='nt' else '')).resolve()
    with logs.open('w') as output:
        p=sp.Popen([str(app),'--range','--size','800x450','--preset','Competitive'],
                   env={**os.environ,'BREAKWATER_ASSETS':str(copy),'RUST_LOG':'info','TIDE_SHADER_DIR':str(shader)},
                   stdout=output,stderr=sp.STDOUT,cwd=tmp)
        def expect(key,count=1):
            end=time.monotonic()+75
            while p.poll() is None and time.monotonic()<end:
                if logs.read_text(errors='ignore').count(key)>=count:
                    return
                time.sleep(.15)
            raise RuntimeError('No event '+key+' '+logs.read_text(errors='ignore')[-1500:])
        try:
            expect('GPU selected')
            expect('resident texture tail')
            expect('full material set ready')
            labels=copy/'maps/caldera.places.json'
            original=labels.read_bytes()
            labels.write_bytes(b'[{"name":"Incomplete"}]')
            expect('Retaining last valid map labels')
            labels.write_bytes(original)
            expect('updated map labels count=')
            config=copy/'config/weapons/aster.json'
            data=json.loads(config.read_text())
            config.write_text('{"invalid": 1}')
            expect('asset update rejected')
            data['clip']=17
            config.write_text(json.dumps(data))
            expect('reloaded map, equipment, hitboxes and effects')
            shutil.copyfile('assets/models/rift.glb',copy/'models/rift.glb')
            expect('updated mesh')
            detail=copy/'textures/detail_3.png'
            detail.write_bytes(b'incomplete')
            expect('texture update rejected')
            assert 'updated texture pair' not in logs.read_text(errors='ignore')
            shutil.copyfile('assets/textures/detail_3.png',detail)
            expect('updated texture pair id=3')
            shutil.copyfile('assets/textures/caldera_light.png',copy/'textures/caldera_light.png')
            expect('updated texture pair id=7')
            shutil.copyfile('assets/textures/fjell_light.png',copy/'textures/fjell_light.png')
            expect('updated texture pair id=8')
            expect("loaded development shaders")
            wgsl=shader/'resolve.wgsl'
            wgsl.write_text('this is not WGSL')
            expect('shader update rejected')
            shutil.copyfile('shaders/resolve.wgsl',wgsl)
            expect('updated shading pipelines')
            # A material palette update invalidates every game mesh, more
            # than the decoder's in-flight limit. Ensure none are starved.
            # Caldera keeps its own drive loaded. Fjell replaces it on a map
            # change. Slipway props are streamed only on entering that course.
            resident = {p.relative_to(copy).as_posix() for p in (copy/'models').rglob('*.glb')}
            resident -= {'models/fjell_drive.glb', 'models/slipway_guard.glb',
                         'models/slipway_mark.glb'}
            resident.add('maps/caldera.glb')
            assert all((copy/name).is_file() for name in resident)
            count = len(resident)
            offset=len(logs.read_text(errors='ignore'))
            (copy/'config/materials.json').touch()
            expect('updated mesh',1+count)
            data=logs.read_text(errors='ignore')[offset:]
            ids=sorted(map(int,re.findall(r'updated mesh id=(\d+)',data)))
            assert ids==list(range(count)), (count,ids)
            assert p.poll() is None
            print(f'PASS rejected invalid labels, rules, texture and WGSL, recovered, updated GLB, lightmap, material pair and {count} meshes')
        finally:
            p.terminate()
            p.wait(timeout=10)
