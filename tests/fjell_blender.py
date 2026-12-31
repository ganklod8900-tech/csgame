"""Verify both source maps, bridge round trip and all 721 frames of Fjell's NLA.

blender -b --factory-startup --python-exit-code 1 --python tests/fjell_blender.py
"""
import json
import sys
import tempfile
from math import dist, sin, pi
from pathlib import Path

import bpy
from mathutils import Vector

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root / "tools/blender_addon"))
import tide_bridge as bridge

bridge.register()
files = root / "assets/maps"
original = json.loads((files / "fjell.json").read_bytes())
assert original == json.loads((files / "fjell_blockout.json").read_bytes())
assert (files / "fjell.nav").read_bytes() == (files / "fjell_blockout.nav").read_bytes()
for name in ("fjell_blockout", "fjell"):
    bpy.ops.wm.open_mainfile(filepath=str(root / f"blender/maps/{name}.blend"), load_ui=False)
    scene = bpy.context.scene
    layer, = [o for o in scene.objects if bridge.role(o) == "navigation"]
    assert layer.hide_render and len(layer.data.polygons) == 9505
    collision = [o for o in scene.objects if bridge.role(o) == "collision"]
    assert len(collision) == 78 and all(o.hide_render for o in collision)
    visual = [o for o in scene.objects if o.type=="MESH" and not o.hide_render]
    assert all(o.data.uv_layers.active and o.data.materials for o in visual)
    with tempfile.TemporaryDirectory() as out:
        scene.tide_root = out
        result, = bridge.export_asset(bpy.context)
        data = json.loads((Path(out) / f"maps/{name}.json").read_bytes())
        for key, expected in original.items():
            if data[key]!=expected and isinstance(expected, list):
                print("Drift", key, [(a,b) for a,b in zip(data[key],expected) if a!=b][:2])
        assert "-0.0," not in json.dumps(data) and "-0.0]" not in json.dumps(data)
        assert data == original, f"Bridge changed metadata of {name}"
        labels = Path(out) / f"maps/{name}.places.json"
        if name == 'fjell':
            assert labels.read_bytes() == (files / labels.name).read_bytes()
            assert len(bridge.places(scene)) >= 20
        else:
            assert not labels.exists()
        assert not result["warnings"], result["warnings"]
        triangles = result["source_triangles"]
        assert (100000 < triangles < 225000) if name=="fjell" else triangles==936
        print("PASS",name,len(visual),"UV meshes,",triangles,"triangles and exact round trip")

bpy.ops.wm.open_mainfile(filepath=str(root/"blender/props/fjell_drive.blend"),load_ui=False)
s = bpy.context.scene
dish, west, east = (s.objects[n] for n in ("Azimuth","Cabin_W","Cabin_E"))
parts = [dish,west,east]
for o in parts:
    track, = o.animation_data.nla_tracks
    assert track.name == "Current" and o.data.uv_layers.active
    track.mute = False
start = []
travel, sweep, gap = [], [], []
for frame in range(1,722):
    s.frame_set(frame)
    if frame==1:
        start = [p.matrix_world.copy() for p in parts]
    assert (dish.matrix_world.translation-start[0].translation).length<1e-5
    sweep.append(dish.rotation_euler.z)
    travel.append(east.matrix_world.translation.x)
    for k, cab in [(-1,west),(1,east)]:
        x,y,z = cab.matrix_world.translation
        q = (5.1-x)/61.
        expected = (x, -32.6-q*13.+k*1.59, 10.84+9.6*q-2.67*sin(pi*q))
        assert dist((x,y,z),expected) < .025, (frame, cab.name, (x,y,z), expected)
        assert max((cab.matrix_world@Vector(v)).y for v in cab.bound_box) < -30.45
    # Conservative 2D circumscribed radii of the 2.9 x 2.04 cabins would
    # overlap. Check the actual oriented corners along the cable normal.
    normal = Vector((-13,61,0)).normalized()
    support = lambda cab: [(cab.matrix_world@Vector(v)).dot(normal) for v in cab.bound_box]
    gap.append(min(support(east))-max(support(west)))
assert min(gap)>.71 and max(travel)-min(travel)>51 and max(sweep)-min(sweep)>1.6
for part, rest in zip(parts, start):
    assert max(abs(a-b) for r,u in zip(rest,part.matrix_world) for a,b in zip(r,u))<1e-4
print(f"PASS 721 frames, fixed bearing, closed loop, minimum cab gap {min(gap):.3f} m")
