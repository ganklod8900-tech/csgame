"""Bake short range self-shadowing for separate pieces of animated equipment.
The rays run against the original Blender mesh. Each moving part has an
independent BVH, so an ejected magazine doesn't carry the receiver's shadow.
"""
from math import cos, pi, sin, sqrt

from mathutils.bvhtree import BVHTree
import numpy as np

CHANNEL = "Tide.Contact"


def hemisphere(count):
    """Deterministic cosine-weighted samples on a Fibonacci disk."""
    golden = pi * (3.0 - sqrt(5.0))
    directions = []
    for i in range(count):
        t = (i + 0.5) / count
        directions.append((cos(i * golden) * sqrt(t),
                           sin(i * golden) * sqrt(t), sqrt(1.0 - t)))
    return directions


def bake(obj, radius=0.042, rays=24, strength=0.68):
    """Write a linear glTF tint per split corner. Units are local metres."""
    if obj.type != "MESH":
        return
    mesh = obj.data
    if not mesh.polygons:
        return
    vertices = [v.co.copy() for v in mesh.vertices]
    bvh = BVHTree.FromPolygons(vertices, [p.vertices[:] for p in mesh.polygons])
    if not bvh:
        raise RuntimeError("Could not build occlusion tree for " + obj.name)
    hemisphere_samples = hemisphere(rays)
    tint = np.ones((len(mesh.loops), 4), dtype=np.float32)
    directions = {}
    memo = {}
    normal_data = mesh.corner_normals
    materials = mesh.materials
    bias = radius * .004
    skip = set()
    for i, material in enumerate(materials):
        if not material:
            continue
        name = material.name.split('#')[0].lower()
        if material.diffuse_color[3] < .999 or name in {'led', 'light', 'screen', 'lens'}:
            skip.add(i)
    for face in mesh.polygons:
        if face.material_index in skip or face.area < 1e-10:
            continue
        for j in face.loop_indices:
            corner = mesh.loops[j]
            index = corner.vertex_index
            n = normal_data[j].vector.copy()
            if n.length_squared < .9:
                continue
            normal = tuple(round(x, 5) for x in n)
            key = (index, normal)
            if key not in memo:
                if normal not in directions:
                    # An arbitrary stable frame is enough for a cosine lobe.
                    tangent = n.orthogonal().normalized()
                    bitangent = n.cross(tangent)
                    directions[normal] = [
                        tangent*x + bitangent*y + n*z
                        for x, y, z in hemisphere_samples
                    ]
                origin = vertices[index] + n * bias
                shadow = 0.
                for ray in directions[normal]:
                    distance = bvh.ray_cast(origin, ray, radius)[3]
                    if distance is not None:
                        # Avoid a discontinuity at the end of the contact radius.
                        shadow += (1.0 - distance / radius) ** 2
                # A small, reproducible palette prevents tiny noise variations
                # from splitting the GPU attribute table for smooth surfaces.
                dark = round(min(1., shadow / rays) * 31) / 31
                memo[key] = 1. - strength * dark
            tint[j, :3] = memo[key]
    old = mesh.color_attributes.get(CHANNEL)
    if old:
        mesh.color_attributes.remove(old)
    attr = mesh.color_attributes.new(name=CHANNEL, domain="CORNER", type="FLOAT_COLOR")
    attr.data.foreach_set("color", tint.ravel())
    mesh.color_attributes.active_color = attr
    obj["tide_contact_radius"] = radius
    obj["tide_contact_samples"] = rays
    print(f"CONTACT  {obj.name}  corners={len(tint)}  split={len(memo)}  "
          f"min={tint[:, 0].min():.3f}  mean={tint[:, 0].mean():.3f}", flush=True)
