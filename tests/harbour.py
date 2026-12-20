"""Verify full six-second motion and pier clearance in the saved Blender source."""
from pathlib import Path
import sys
import bpy
from mathutils import Vector

root=Path(sys.argv[sys.argv.index("--")+1]) if "--" in sys.argv else Path(__file__).resolve().parents[1]
bpy.ops.wm.open_mainfile(filepath=str(root/"blender/props/caldera_drive.blend"),load_ui=False)
scene=bpy.context.scene
assert scene.render.fps==30 and scene.frame_end==181
boat=bpy.data.objects['Sounding_14']
assert boat.type=='MESH' and boat.data.uv_layers.active
rotors=[p for p in scene.objects if p.name.startswith(('Intake_','Turbine_'))]
assert len(rotors)==12
parts=[boat]+rotors
for p in parts:
    track,=p.animation_data.nla_tracks
    assert track.name=='Current'
    track.mute=False
samples=[]
edge=-1e9
for frame in range(1,182):
    scene.frame_set(frame)
    if frame==1:
        rest=[p.matrix_world.copy() for p in parts]
    for p,m in zip(rotors,rest[1:]):
        assert (p.matrix_world.translation-m.translation).length<1e-5
    pos=boat.matrix_world.translation
    samples.append(pos.z)
    assert abs(pos.x+42.34)<.035 and abs(pos.y+8.)<.0001
    edges=[boat.matrix_world@Vector(point) for point in boat.bound_box]
    edge=max(edge,max(p.x for p in edges))
    assert min(p.z for p in edges)<-2.45<max(p.z for p in edges)
for p,m in zip(parts,rest):
    assert max(abs(x-y) for a,b in zip(p.matrix_world,m) for x,y in zip(a,b))<.00001
assert max(samples)-min(samples)>.13 and max(samples)-min(samples)<.18
assert edge< -40.15, f"launch touches fenders at {edge}"
print(f"PASS 181 frames, hull travel {max(samples)-min(samples):.3f} m, minimum lateral clearance {-40.12-edge:.3f} m")

