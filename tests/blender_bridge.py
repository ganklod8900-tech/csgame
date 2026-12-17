"""blender --background --factory-startup --python-exit-code 1 --python tests/blender_bridge.py"""
from pathlib import Path
import bpy
import sys
import json
import tempfile
import shutil

root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'tools/blender_addon'))
import tide_bridge as bridge
bridge.register()
with tempfile.TemporaryDirectory() as temp:
    out=Path(temp)
    def scene(asset):
        bpy.ops.wm.open_mainfile(filepath=str(root/'blender'/(asset+'.blend')))
        s=bpy.context.scene
        s.tide_root=str(out)
        return s
    s=scene('maps/caldera')
    assert bpy.ops.tide.validate()=={'FINISHED'}
    reports=bridge.export_asset(bpy.context)
    assert reports[0]["source_triangles"]>100000 and not reports[0]["warnings"]
    original=json.loads((root/'assets/maps/caldera.json').read_text())
    edited=json.loads((out/'maps/caldera.json').read_text())
    for key,values in original.items():
        if values!=edited[key]:
            if isinstance(values,list):
                print('diff',key,len(values),len(edited[key]),[(a,b) for a,b in zip(values,edited[key]) if a!=b][:4])
            else:
                print('diff',key,values,edited[key])
    assert original==edited,"map metadata drift"
    assert len([o for o in s.objects if bridge.role(o)=='collision'])==70
    assert len(reports[0]['materials'])>10
    shutil.copy2(root/'assets/maps/caldera.nav',out/'maps')
    assert bpy.ops.tide.load_nav()=={'FINISHED'}
    col=next(o for o in s.objects if bridge.role(o)=='collision')
    col.rotation_euler.z=.12
    bpy.context.view_layer.update()
    try:
        bridge.gameplay(s)
        raise AssertionError('rotated solid should have failed')
    except ValueError:
        pass
    col.rotation_euler.z=0
    s.tide_role='lights'
    assert bpy.ops.tide.create()=={'FINISHED'}
    bpy.context.view_layer.update()
    assert len(bridge.gameplay(s)['lights'])==len(original['lights'])+1
    s=scene('weapons/rift')
    s.tide_kind='ANIM'
    r=bridge.export_asset(bpy.context)[0]
    assert not r["warnings"] and len(r["animations"])>=11 and 'Fire' in r['animations']
    assert bpy.ops.tide.auto()=={'FINISHED'}
    s.tide_kind='MODEL'
    s.tide_name='test_auto'
    bpy.ops.wm.save_as_mainfile(filepath=str(out/'saved.blend'))
    assert (out/'models/test_auto.glb').is_file()
    s=scene('characters/cinder')
    assert not bridge.AUTO
    r=bridge.export_asset(bpy.context)[0]
    assert r['skins'] and 'Death' in r['animations']
    print('BRIDGE PASS',r['skins'],r['animations'])
bridge.unregister()
