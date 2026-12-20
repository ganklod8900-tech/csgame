"""Read Blender's GLB export independently of the renderer, with optional baseline."""
from pathlib import Path
import argparse
import hashlib
import json
import struct


def glb(path):
    data = path.read_bytes()
    tag, version, length, size, chunk = struct.unpack_from("<4sIII4s", data)
    assert (tag, version, length, chunk) == (b'glTF', 2, len(data), b'JSON')
    n, tag = struct.unpack_from("<I4s", data, 20 + size)
    assert tag == b'BIN\0' and 28 + size + n == length
    return json.loads(data[20:20+size]), memoryview(data)[28+size:]


def shape(doc):
    sockets = [node for node in doc['nodes'] if node.get('name', '').startswith('Socket.')]
    clips = [(clip['name'], len(clip['channels'])) for clip in doc.get('animations', [])]
    skins = [len(skin['joints']) for skin in doc.get('skins', [])]
    triangles = sum(doc['accessors'][prim['indices']]['count'] // 3
                    for mesh in doc['meshes'] for prim in mesh['primitives'])
    return sockets, clips, skins, triangles


def animation_signature(doc, data):
    """Compare joint identity, bind matrices, target nodes and key values."""
    def payload(index):
        a = doc['accessors'][index]
        view = doc['bufferViews'][a['bufferView']]
        assert a['componentType'] == 5126 and 'sparse' not in a
        width = {'SCALAR': 4, 'VEC3': 12, 'VEC4': 16, 'MAT4': 64}[a['type']]
        start = view.get('byteOffset', 0) + a.get('byteOffset', 0)
        stride = view.get('byteStride', width)
        digest = hashlib.sha256()
        for i in range(a['count']):
            offset = start + stride * i
            assert offset + width <= len(data)
            digest.update(data[offset:offset+width])
        return (a['count'], a['type'], digest.digest())

    def name(idx):
        return doc['nodes'][idx]['name']
    binds = [(tuple(map(name, skin['joints'])), payload(skin['inverseBindMatrices']))
             for skin in doc.get('skins', [])]
    keys = []
    for clip in doc.get('animations', []):
        for channel in clip['channels']:
            sampler = clip['samplers'][channel['sampler']]
            target = channel['target']
            keys.append((clip['name'], name(target['node']), target['path'],
                         sampler.get('interpolation', 'LINEAR'),
                         payload(sampler['input']), payload(sampler['output'])))
    return sorted(binds), sorted(keys)


def inspect(path, baseline):
    doc, data = glb(path)
    sockets, clips, skins, triangles = shape(doc)
    if baseline:
        old, previous = glb(baseline / path.name)
        assert shape(old) == shape(doc), f"Motion or topology changed in {path}"
        assert animation_signature(old, previous) == animation_signature(doc, data), path
    suit = path.stem.removesuffix('_lod') in ('cinder', 'sounder')
    assert triangles > 0
    if suit:
        assert skins == [19] and len(clips) == 15
    else:
        assert any(s['name'] == "Socket.Muzzle" for s in sockets)
    count = 0
    values = set()
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            attrs = prim["attributes"]
            mat = doc['materials'][prim['material']]['name'].split('#')[0]
            protected = suit and mat in {
                'visor', 'visor_glint', 'paintstripe', 'accent', 'eye', 'idcloth', 'logo', 'stencil'}
            colors = doc["accessors"][attrs["COLOR_0"]]
            assert colors['count'] == doc["accessors"][attrs['POSITION']]['count']
            assert colors["componentType"] == 5123 and colors["normalized"]
            assert colors["type"] == 'VEC4'
            view = doc['bufferViews'][colors["bufferView"]]
            start = view.get("byteOffset", 0) + colors.get("byteOffset", 0)
            stride = view.get("byteStride", 8)
            for i in range(colors["count"]):
                r, g, b, a = struct.unpack_from("<4H", data, start + i * stride)
                assert r == g == b and a == 65535 and r > 0
                if protected:
                    assert r == 65535, f"Team marker {mat} darkened"
                values.add(r)
            count += colors['count']
    assert 1 < len(values) <= 32 and max(values) == 65535
    print(f"{path.stem}: {count} painted vertices, {len(values)} values, "
          f"{triangles} triangles, {len(sockets)} sockets, {len(clips)} clips, {len(skins)} skins")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    for path in args.files:
        inspect(path, args.reference)
