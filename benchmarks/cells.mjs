// Offline geometry audit. No graphics driver or Rust binaries required.
// Deliberately restricted to Tide's static Blender map exports, not a general glTF loader.
// Usage from the workspace root: node benchmarks/cells.mjs [--sweep]
import { readFileSync } from "node:fs";
import { strict as assert } from "node:assert";

const axes = [0, 1, 2];
const f32 = Math.fround;
const sum = items => items.reduce((acc, item) => acc + item.size, 0);
function build(bytes) {
    const buffer = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    assert.equal(buffer.getUint32(0, true), 0x46546c67);
    assert.equal(buffer.getUint32(4, true), 2);
    assert.equal(buffer.getUint32(8, true), bytes.length);
    const header = buffer.getUint32(12, true);
    const doc = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + header)));
    const view = index => {
        const a = doc.accessors[index], v = doc.bufferViews[a.bufferView];
        assert(!v.byteStride && !a.sparse && v.buffer === 0);
        const bytesPerElement = {5121: Uint8Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array};
        const Type = bytesPerElement[a.componentType];
        assert(Type && ["SCALAR", "VEC3"].includes(a.type));
        const offset = bytes.byteOffset + 28 + header + (v.byteOffset || 0) + (a.byteOffset || 0);
        return new Type(bytes.buffer, offset, a.count * (a.type === "SCALAR" ? 1 : 3));
    };
    const groups = new Map();
    let glass = 0, opaque = 0;
    for (const node of doc.nodes) {
        assert(!node.matrix && !node.scale && !node.translation && !node.rotation && node.skin === undefined);
        const mesh = doc.meshes[node.mesh];
        if (!mesh) continue;
        for (const prim of mesh.primitives) {
            assert((prim.mode ?? 4) === 4 && prim.attributes.COLOR_0 === undefined);
            const points = view(prim.attributes.POSITION);
            const indices = view(prim.indices);
            assert.equal(indices.length % 3, 0);
            const color = doc.materials[prim.material]?.pbrMetallicRoughness?.baseColorFactor;
            if ((color?.[3] ?? 1) < 0.999) {
                glass += indices.length / 3;
                continue;
            }
            opaque += indices.length / 3;
            for (let i = 0; i < indices.length; i += 3) {
                const lo = [], hi = [], coord = [];
                let wide = false;
                for (const d of axes) {
                    const a = points[3 * indices[i] + d], b = points[3 * indices[i+1] + d], c = points[3 * indices[i+2] + d];
                    assert(Number.isFinite(a + b + c));
                    lo[d] = Math.min(a, b, c);
                    hi[d] = Math.max(a, b, c);
                    wide ||= f32(hi[d] - lo[d]) > 12;
                    const center = f32(f32(f32(a + b) + c) / 3);
                    coord[d] = Math.floor(f32(center / 4.5));
                }
                const name = wide ? "*" : coord.join(",");
                const prev = groups.get(name);
                if (!prev) groups.set(name, {lo, hi, coord: wide ? null : coord, size: 1});
                else {
                    for (const d of axes) {
                        prev.lo[d] = Math.min(prev.lo[d], lo[d]);
                        prev.hi[d] = Math.max(prev.hi[d], hi[d]);
                    }
                    prev.size++;
                }
            }
        }
    }
    const fine = [...groups.values()];
    assert.equal(sum(fine), opaque);
    return {fine, opaque, glass};
}

function views(map) {
    const eyes = [...map.spawns.map(s => s.center), ...map.cover, ...map.sites.map(s => s.center)];
    const result = [], vertical = Math.tan(36 * Math.PI / 180), horizontal = vertical * 16 / 9;
    for (const [x, y, z] of eyes) for (let i = 0; i < 8; i++) for (const pitch of [-8, 12]) {
        const a = i * Math.PI / 4, b = pitch * Math.PI / 180;
        const w = [Math.sin(a) * Math.cos(b), Math.sin(b), -Math.cos(a) * Math.cos(b)];
        const right = [Math.cos(a), 0, Math.sin(a)];
        const up = [-Math.sin(a) * Math.sin(b), Math.cos(b), Math.cos(a) * Math.sin(b)];
        const planes = [];
        function add(axis, sign, scale, distance) {
            const n = axes.map(d => axis[d] * sign + w[d] * scale);
            planes.push([n[0], n[1], n[2], distance + x*n[0] + (y + 1.62)*n[1] + z*n[2]]);
        }
        add(w, 1, 0, 0.05);
        add(right, 1, horizontal, 0);
        add(right, -1, horizontal, 0);
        add(up, 1, vertical, 0);
        add(up, -1, vertical, 0);
        add(w, -1, 0, -400);
        result.push(planes);
    }
    return result;
}

// Clip a conservative world-space box against the six frustum planes.
// This stops before the GPU's depth test, tile reduction and occlusion pass.
function visible(box, planes) {
    const lo = box.lo, hi = box.hi;
    for (const p of planes) {
        const support = p[0] * (p[0]>0 ? hi[0] : lo[0]) +
                        p[1] * (p[1]>0 ? hi[1] : lo[1]) +
                        p[2] * (p[2]>0 ? hi[2] : lo[2]);
        if (support < p[3]) return false;
    }
    return true;
}
function tally(groups, cameras) {
    return cameras.map(planes => {
        let cells = 0, triangles = 0;
        for (const box of groups) {
            if (visible(box, planes)) {
                cells++;
                triangles += box.size;
            }
        }
        return {cells, triangles};
    });
}

function mergeSparse(fine, width, capacity, threshold, limit) {
    const result = [], pending = new Map();
    const order = (a,b) => a.coord[0] - b.coord[0] || a.coord[1] - b.coord[1] || a.coord[2] - b.coord[2];
    const sparse = [];
    for (const b of fine) {
        if (!b.coord || b.size > threshold) result.push(b);
        else sparse.push(b);
    }
    for (const b of sparse.sort(order)) {
        // Negative axes must round toward minus infinity, matching div_euclid.
        const key = b.coord.map(d => Math.floor(d / width)).join(",");
        const current = pending.get(key);
        if (!current || current.size + b.size > capacity ||
            axes.some(d => f32(Math.max(current.hi[d], b.hi[d]) - Math.min(current.lo[d], b.lo[d])) > limit)) {
            const cell = {lo: b.lo.slice(), hi: b.hi.slice(), size: b.size};
            pending.set(key, cell);
            result.push(cell);
        } else {
            for (const d of axes) {
                current.lo[d] = Math.min(current.lo[d], b.lo[d]);
                current.hi[d] = Math.max(current.hi[d], b.hi[d]);
            }
            current.size += b.size;
        }
    }
    return result;
}
function evaluate(input, cameras, before, options) {
    const compact = mergeSparse(input.fine, ...options);
    assert.equal(sum(compact), input.opaque);
    const after = tally(compact, cameras);
    let oldCells = 0, oldTriangles = 0, cells = 0, triangles = 0, worst = 0, worstRatio = 0;
    for (let i = 0; i < after.length; i++) {
        const old = before[i], next = after[i];
        assert(next.triangles >= old.triangles, "lost geometry in view " + i);
        oldCells += old.cells;
        cells += next.cells;
        oldTriangles += old.triangles;
        triangles += next.triangles;
        worst = Math.max(worst, next.triangles - old.triangles);
        worstRatio = Math.max(worstRatio, (next.triangles - old.triangles) / Math.max(1, old.triangles));
    }
    const pct = x => Number((100 * x).toFixed(3));
    return {options, groups: compact.length, oldCells, cells, oldTriangles, triangles,
        fewerCellsPct:pct(1-cells/oldCells), extraTrianglesPct:pct(triangles/oldTriangles-1),
        worstExtraTriangles:worst, worstExtraPct:pct(worstRatio)};
}
function profile(input, map, variants) {
    const cameras = views(map);
    const before = tally(input.fine, cameras);
    return {opaque:input.opaque, glass:input.glass, groups:input.fine.length, views:cameras.length,
        variants:variants.map(opt=>evaluate(input, cameras, before, opt))};
}

const current = [4, 16, 4, 40];
// Each configuration is [grid width, triangle budget, maximum child size, maximum box edge in metres].
const alternatives = [
    [4,16,4,18], [4,24,6,16], [4,32,8,18], [4,32,8,20], [3,32,8,18],
    [2,32,8,18], [4,16,8,15], [5,24,6,16], [5,24,6,20], [6,24,6,24],
    [5,32,8,24], [4,16,4,14], [4,32,8,16],
];
const variants = process.argv.includes("--sweep") ? [current, ...alternatives] : [current];
const json = path => JSON.parse(readFileSync(path, "utf8"));
const catalog = json("assets/catalog.json");
const result = {};
for (const name of ["caldera", "fjell"]) {
    const file = "maps/" + name + ".glb";
    const raw = readFileSync("assets/" + file);
    const entry = catalog.find(a => a.file === file);
    assert.equal(raw.length, entry.size);
    const input = build(raw);
    assert.equal(input.opaque + input.glass, entry.triangles);
    const report = profile(input, json("assets/maps/" + name + ".json"), variants);
    const chosen = report.variants[0];
    assert(chosen.groups < report.groups);
    assert(chosen.fewerCellsPct >= 40 && chosen.extraTrianglesPct < 1 && chosen.worstExtraPct < 5,
        "inspect the map-specific tradeoff before adopting the new layout");
    result[name] = {checksum:entry.checksum, ...report};
}
console.log(JSON.stringify(result, null, 2));
