"""Rebake Blender vertex shading for existing game-ready weapon sources.

    blender -b --factory-startup --python-exit-code 1 -P tools/blender/bake_contacts.py -- --out DIR rift rift_world

Writes to a staging directory. Review before replacing the working files.
"""
import argparse
from pathlib import Path
import sys
import bpy

source = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(source / "blender/scripts"))
import arsenal
import contact
import kit

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--out", type=Path, required=True)
parser.add_argument("items", nargs="*")
opts = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])
kit.root = opts.out.resolve()
if kit.root == source:
    raise ValueError("Use a staging directory to preserve original sources")
available = [name + suffix for suffix in ("", "_world") for name in arsenal.names]
for name in opts.items or available:
    if name not in available:
        raise ValueError(f"Unknown weapon {name}")
    src = source / "blender/weapons" / (name + ".blend")
    bpy.ops.wm.open_mainfile(filepath=str(src), load_ui=False)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.context.preferences.edit.use_global_undo = False
    for obj in bpy.context.scene.objects:
        if obj.type == "MESH":
            contact.bake(obj)
    kit.save("weapons/" + name)
    animate = not name.endswith("_world") or arsenal.names.index(name.removesuffix("_world")) < 5
    kit.export("models/" + name, anim=animate)
