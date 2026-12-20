"""Validate five practice tracks, round-trip Tide Bridge metadata and play both NLA actions."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import sys

import bpy
from mathutils import Vector

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root/"tools/blender_addon"))
import tide_bridge as bridge

bridge.register()
try:
    with TemporaryDirectory(prefix="slipway-") as folder:
        out = Path(folder)
        bpy.ops.wm.open_mainfile(filepath=str(root/"blender/maps/slipway.blend"), load_ui=False)
        scene = bpy.context.scene
        scene.tide_root = folder
        assert scene.tide_practice and bridge.map_export(scene)
        assert bpy.ops.tide.validate() == {"FINISHED"}
        report, = bridge.export_asset(bpy.context)
        data = json.loads((out/"maps/slipway.json").read_text())
        original = json.loads((root/"assets/maps/slipway.json").read_text())
        assert original == data, {k:v for k,v in data.items() if original[k] != v}
        assert report["source_triangles"] > 30000 and len(report["materials"]) >= 20
        assert len(data["targets"]) == 5 and len(data["solids"]) == 22
        assert data["sites"] == [] and len(data["spawns"]) == 1
        assert report["meshes"] == 1 and not report["warnings"]
        # Removing a lane should not silently export different hitboxes.
        first = scene.objects["targets_0"]
        first["tide_role"] = "visual"
        try:
            bridge.gameplay(scene)
            raise AssertionError("missing fifth rail accepted")
        except ValueError as e:
            assert "Slipway" in str(e)
        first["tide_role"] = "targets"
        scene.tide_practice = False
        try:
            bridge.gameplay(scene)
            raise AssertionError("accepted practice data as a competitive map")
        except ValueError as e:
            assert "реле" in str(e)
        for plate in ("slipway_mark","slipway_guard"):
            bpy.ops.wm.open_mainfile(filepath=str(root/f"blender/props/{plate}.blend"), load_ui=False)
            scene = bpy.context.scene
            scene.tide_root = folder
            assert not bridge.map_export(scene)
            assert scene.render.fps == 30 and scene.frame_end == 7
            obs = scene.objects
            moving, fixed = obs["Stencil"], obs["Slider"]
            for obj in (moving, fixed):
                assert obj.data.uv_layers.active and obj.data.materials
            track, = moving.animation_data.nla_tracks
            assert track.name == "Stand"
            track.mute = False
            heights = []
            axis = Vector((0,0,.164))
            for f in range(1,8):
                scene.frame_set(f)
                assert (moving.matrix_world.translation-axis).length < .0002
                assert fixed.matrix_world.translation.length < .0001
                heights.append(max((moving.matrix_world@v.co).z for v in moving.data.vertices))
            assert heights[0] < .37 and 1.73 < heights[-1] < 1.78, heights
            assert heights[2] > .5 and min(heights[-3:]) > 1.7, heights
            scene.frame_set(1)
            track.mute = True
            bpy.context.view_layer.update()
            report, = bridge.export_asset(bpy.context)
            assert report["animations"] == ["Stand"] and report["meshes"] == 2
            assert bridge.gltf_summary(root/f"assets/models/{plate}.glb")["animations"] == ["Stand"]
            print(plate, [round(h, 3) for h in heights])
        print("PASS Slipway map, five tracks, 22 solids and two Stand actions")
finally:
    bridge.unregister()
