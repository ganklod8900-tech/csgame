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
data={'meshes':[{'primitives':[{'attributes':{'POSITION':0,'COLOR_0':1}}]}],
      'accessors':[{'count':4},dict(count=4,type='VEC3',componentType=5126)]}
assert bridge.painted_vertices(data)==4
for kind in (5121,5123):
    data['accessors'][1].update(type='VEC4',componentType=kind,normalized=True)
    assert bridge.painted_vertices(data)==4
for change in (dict(count=3),dict(type='VEC2'),dict(normalized=False),dict(componentType=5125)):
    saved=data['accessors'][1].copy()
    data['accessors'][1].update(change)
    try:
        bridge.painted_vertices(data)
        raise AssertionError('invalid vertex colours accepted')
    except ValueError:
        pass
    data['accessors'][1]=saved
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
    places=out/'maps/caldera.places.json'
    assert places.read_bytes()==(root/'assets/maps/caldera.places.json').read_bytes()
    assert len(bridge.places(s))>=20
    assert all(o.hide_render for o in s.objects if bridge.role(o)=='places')
    s.tide_role='places'
    s.cursor.location=(1.,3.,4.)
    assert bpy.ops.tide.create()=={'FINISHED'}
    obj=bpy.context.object
    obj['tide_place']='Проход'
    obj.scale=(2.,4.,1.)
    assert bpy.ops.tide.export_places()=={'FINISHED'}
    before=places.read_bytes()
    assert json.loads(before)[-1]==dict(name='Проход',min=[-1.,-7.],max=[3.,1.])
    assert bridge.gameplay(s)==original
    for name,turn in [('Проход',.4),('Очень длинная строка для HUD',0.),(' ',0.)]:
        obj['tide_place']=name
        obj.rotation_euler.z=turn
        bpy.context.view_layer.update()
        try:
            bridge.export_places(s,places)
            raise AssertionError('invalid map label accepted')
        except ValueError:
            assert places.read_bytes()==before
    bpy.data.objects.remove(obj,do_unlink=True)
    assert bpy.ops.tide.export_places()=={'FINISHED'}
    assert places.read_bytes()==(root/'assets/maps/caldera.places.json').read_bytes()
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
    assert r['painted_vertices']>30000 and r['skins']==2
    assert bpy.ops.tide.auto()=={'FINISHED'}
    s.tide_kind='MODEL'
    s.tide_name='test_auto'
    bpy.ops.wm.save_as_mainfile(filepath=str(out/'saved.blend'))
    assert (out/'models/test_auto.glb').is_file()
    assert bridge.gltf_summary(out/'models/test_auto.glb')['painted_vertices']==r['painted_vertices']
    s=scene('characters/cinder')
    assert not bridge.AUTO
    r=bridge.export_asset(bpy.context)[0]
    assert r['skins'] and 'Death' in r['animations'] and r['painted_vertices']>30000
    print('BRIDGE PASS',r['skins'],r['animations'])
bridge.unregister()
