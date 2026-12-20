"""Check the saved Blender scenes, including both thumb presses and indicator order."""
import bpy
from mathutils import Vector
from pathlib import Path
from math import isfinite
import sys

root = Path(sys.argv[sys.argv.index("--")+1]) if "--" in sys.argv else Path(__file__).resolve().parents[1]
actions = ("Pair","Reset")
refs = {}

def select(label):
    tracks = 0
    for obj in scene.objects:
        if not obj.animation_data:
            continue
        for track in obj.animation_data.nla_tracks:
            assert track.name in actions
            track.mute = track.name != label
            if not track.mute:
                tracks += 1
    assert tracks >= 16

for model in ("link","link_world"):
    fp = model == "link"
    bpy.ops.wm.open_mainfile(filepath=str(root / f"blender/props/{model}.blend"), load_ui=False)
    scene = bpy.context.scene
    assert scene.render.fps == 30 and scene.frame_end == 91
    obj = scene.objects
    for part in obj:
        if part.type != "MESH":
            continue
        assert part.data.uv_layers.active and part.data.materials
        assert all(isfinite(value) for vert in part.data.vertices for value in vert.co)
        assert len(part.data.polygons) > 0
    assert len([part for part in obj if part.type=="ARMATURE"]) == (2 if fp else 0)
    for label in actions:
        select(label)
        last = 0
        contacts = set()
        for frame in range(1,92):
            scene.frame_set(frame)
            inv = obj["Console"].matrix_world.inverted()
            state = {}
            count = 0
            for color in actions:
                lit = []
                for i in range(12):
                    bar = obj[f"{color}.{i:02}"]
                    if (inv @ bar.matrix_world).translation.y < -.0264:
                        lit.append(i)
                assert lit == list(range(len(lit))), (model,frame,lit)
                if color == label:
                    count = len(lit)
                else:
                    assert not lit,(model, label, color, frame, lit)
            assert count >= last
            last = count
            for side in (".L",".R"):
                button = obj["Acknowledge"+side]
                p = (inv @ button.matrix_world).translation
                state[side] = tuple(p)
                if p.y > -.0261:
                    contacts.add(side)
                    if fp:
                        rig = obj["GloveRig"+side]
                        tip = inv @ rig.matrix_world @ rig.pose.bones["Tip4"+side].tail
                        assert (tip-p).length < .024, (label, side, frame, tip, p)
            state["sweep"] = tuple((inv @ obj["Sweep"].matrix_world).to_quaternion())
            if fp:
                refs[label,frame] = state
            else:
                for key in state:
                    assert (Vector(refs[label,frame][key])-Vector(state[key])).length < .0001
            if frame == 1:
                assert count == 0
            if frame == 45:
                assert 5 <= count <= 7
        assert last == 12
        assert contacts == {".L",".R"}
        print(f"PASS {model} {label} · 91 frames · both buttons · {last} indicators")
