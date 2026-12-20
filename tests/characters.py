"""blender -b --factory-startup --python-exit-code 1 --python tests/characters.py

Inspect the saved authoring data. Rust also tests the imported animation cache.
"""
from pathlib import Path
import bpy
from mathutils import Vector, Matrix

library = Path(__file__).resolve().parents[1] / "blender" / "characters"
cycles = {"Walk", "Run", "Strafe.L", "Strafe.R", "Crouch", "Crouch.Walk", "Crouch.L", "Crouch.R"}
actions = {"Idle", "Jump", "Death", "Hurt", "Reload", "Switch", "Fire"}

def verify(path):
    bpy.ops.wm.open_mainfile(filepath=str(path), load_ui=False)
    s = bpy.context.scene
    rig = bpy.data.objects['Operator']
    mesh, = [obj for obj in s.objects if obj.type == 'MESH']
    assert len(mesh.data.uv_layers) >= 1 and mesh.find_armature() == rig
    assert mesh['tide_contact_parts'] == 17 and mesh['tide_contact_samples'] == 24
    colors = mesh.data.color_attributes.active_color
    assert colors.name == 'Tide.Contact' and colors.domain == 'CORNER'
    assert len(colors.data) == len(mesh.data.loops)
    assert .47 < min(entry.color[0] for entry in colors.data) < .65
    assert all(v.groups and abs(sum(w.weight for w in v.groups)-1)<0.0001 for v in mesh.data.vertices)
    assert len(rig.data.bones) == 19 and s.render.fps == 30
    ad = rig.animation_data
    assert set(ad.nla_tracks.keys()) == cycles | actions
    for t in ad.nla_tracks:
        t.mute = True
    profiles = {}
    for track in ad.nla_tracks:
        for bone in rig.pose.bones:
            bone.matrix_basis = Matrix.Identity(4)
        action = track.strips[0].action
        assert len(action.fcurves) and action.frame_range[1] > 1
        if track.name not in cycles:
            continue
        ad.action = action
        planted, elevated = [], []
        for frame in range(1, int(action.frame_range[1])+1):
            s.frame_set(frame)
            soles = []
            for k, side in [(1, '.R'), (-1, '.L')]:
                b = rig.pose.bones['Foot'+side]
                m = b.matrix @ b.bone.matrix_local.inverted()
                soles.append(min((m @ Vector((k*.15,y,.002))).z for y in [-.063,.18]))
            planted.append(min(soles))
            elevated.append(max(soles))
        ad.action = None
        contact = (min(planted), max(planted), max(elevated))
        assert contact[0] > -.005, (path, track.name, contact)
        if track.name == "Run":
            assert .02 < contact[1] < .06
        else:
            assert contact[1] < .009, (path, track.name, contact)
        if track.name != "Crouch":
            assert contact[2] > .04
        profiles[track.name] = (planted, elevated)
    tris = sum(len(p.vertices)-2 for p in mesh.data.polygons)
    print(f"{path.stem}: {tris} triangles, {len(ad.nla_tracks)} actions, contacts valid", flush=True)
    return profiles, tris

reference = None
for name in ['sounder','cinder']:
    high, budget = verify(library/(name+'.blend'))
    low, reduced = verify(library/(name+'_lod.blend'))
    assert reduced < budget/4 and high == low
    if reference is not None:
        assert reference == high
    reference = high
print("PASS both teams and LODs")
