"""Build an arena in Blender (+Y north), then export collision and marker data.

Keep simulation geometry, render meshes and the optional navigation overlay
separate in the source. The semantic layers can be edited with Tide Bridge.
"""
import json
import os
import sys

from kit import bpy, empty, Mesh, root, save, export


def point(x, y, z):
    return [round(x, 4), round(z, 4), round(-y, 4)]


class Stage:
    def __init__(self, name, bounds, detail):
        self.detail = detail
        self.data = dict(name=name, bounds=bounds, solids=[], spawns=[], sites=[],
                         lights=[], targets=[], ladders=[], cover=[], props=[])
        self.collision = bpy.data.collections.new("Collision")
        bpy.context.scene.collection.children.link(self.collision)
        self.layers = {}

    def group(self, name):
        if name not in self.layers:
            self.layers[name] = Mesh(name)
        return self.layers[name]

    def marker(self, key, pos, **props):
        xyz = point(*pos)
        self.data[key].append(dict(center=xyz, **props) if props else xyz)

    def block(self, c, d, material, surface="Stone", group="Structure", bevel=0.):
        assert min(d)>0 and surface in ("Stone","Metal","Glass","Wood")
        colliders = self.data["solids"]
        idx = len(colliders)
        colliders.append(dict(center=point(*c), size=point(d[0], -d[1], d[2]), surface=surface))
        mesh = Mesh(f"COL_{idx:03d}")
        mesh.box(c, d, material)
        proxy = mesh.finish(pivot=c)
        proxy.hide_render=True
        proxy.display_type="WIRE"
        proxy.hide_set(True)
        proxy["tide_role"]="collision"
        proxy["tide_order"]=idx
        proxy["tide_surface"]=surface
        self.collision.objects.link(proxy)
        bpy.context.collection.objects.unlink(proxy)
        self.group(group).box(c,d,material,b=bevel if self.detail else 0)

    def wall(self, x, y, w, d, h, mat, base=0., **kwargs):
        self.block((x,y,base+h*.5),(w,d,h),mat,**kwargs)

    def finish(self, filename, include_nav=True):
        scene=bpy.context.scene
        scene["tide_label"]=self.data["name"]
        scene["tide_bounds"]=self.data["bounds"]
        triangles=0
        for mesh in self.layers.values():
            if mesh.faces:
                mesh.finish(uv=.32)
                triangles+=sum(len(f)-2 for f in mesh.faces)
        for key in ("spawns","sites","ladders","lights","targets","cover","props"):
            for idx,record in enumerate(self.data[key]):
                props=record if isinstance(record,dict) else {}
                x,z,y=props.get("center",record)
                obj=empty(f"{key}_{idx}",(x,-y,z))
                obj["tide_role"]=key
                obj["tide_order"]=idx
                obj.hide_render=True
                if key=="spawns":
                    obj.rotation_euler.z=-props["yaw"]
                    obj.empty_display_type="SINGLE_ARROW"
                elif key=="sites":
                    obj.empty_display_type="CIRCLE"
                    obj.empty_display_size=props["radius"]
                else:
                    obj.empty_display_type="SPHERE"
                    obj.empty_display_size=.24
                for k,v in props.items():
                    if k!="center":
                        obj[k]=v
        nav=root/f"assets/maps/{filename}.nav"
        if include_nav and nav.is_file():
            sys.path.insert(0,str(root/"tools/blender_addon"))
            from tide_bridge import import_navigation
            print("Nav overlay",import_navigation(scene,nav))
        if filename == "fjell":
            from places import install
            install(scene, filename)
        save("maps/"+filename)
        export("maps/"+filename)
        path=root/f"assets/maps/{filename}.json"
        tmp=path.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(self.data,indent=1)+"\n",encoding="utf-8")
        os.replace(tmp,path)
        print(filename, len(self.data["solids"]), "colliders,",triangles,"triangles")
