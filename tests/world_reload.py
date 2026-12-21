"""Inspect the saved operator reload NLA tracks in Blender, before glTF import."""
from math import isfinite
from pathlib import Path
import sys

import bpy

root = Path(sys.argv[sys.argv.index("--") + 1]) if "--" in sys.argv else Path(__file__).resolve().parents[1]


def close(a, b, label):
    delta = a.inverted() @ b
    assert delta.translation.length < 0.00002, (label, delta.translation)
    assert delta.to_quaternion().angle < 0.001, (label, delta.to_quaternion().angle)


for weapon in ("rift", "aster", "kestrel", "flux", "quarry"):
    source = root / f"blender/weapons/{weapon}_world.blend"
    bpy.ops.wm.open_mainfile(filepath=str(source), load_ui=False)
    scene = bpy.context.scene
    obj = scene.objects
    pump = weapon == "quarry"
    assert scene.render.fps == 30
    assert obj["Socket.Load"].parent == obj["Magazine"]
    if not pump:
        assert obj["Socket.Cycle"].parent == obj["Bolt"]
    support = obj["Socket.Left"]
    rest = support.matrix_world.copy()
    for label in ("Reload", "Empty Reload"):
        for part in obj:
            if part.animation_data:
                for track in part.animation_data.nla_tracks:
                    track.mute = track.name != label
        distance = 0.0
        travel = 0.0
        for n in range(59 if label == "Empty Reload" else 47):
            scene.frame_set(1 + n)
            hand = support.matrix_world
            key = (weapon, label, n)
            assert all(isfinite(c) for row in hand for c in row), key
            if n == 0:
                close(hand, rest, key)
                start = obj["Magazine"].matrix_world.translation.copy()
            if (pump and n <= 37) or (not pump and 9 <= n <= 34):
                close(obj["Socket.Load"].matrix_world, hand, key)
            if not pump and label == "Empty Reload" and 44 <= n <= 51:
                close(obj["Socket.Cycle"].matrix_world, hand, key)
            travel = max(travel, (obj["Magazine"].matrix_world.translation - start).length)
            distance = max(distance, (hand.translation - rest.translation).length)
        close(hand, rest, key)
        assert 0.08 < travel < 0.4 and 0.08 < distance < 0.7, (key, travel, distance)
        print(f"{weapon} {label}: {travel*1000:.0f} mm part / {distance*1000:.0f} mm hand")
print("Verified both operator reloads in five saved weapon scenes")
