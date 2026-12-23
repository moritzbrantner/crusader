"""Builds the soldiers: blender -b --python art/figures/build.py -- [--only Knight,...] [--preview DIR] [--out DIR]

Writes one GLB a class (three levels of detail, one primitive a material), skeleton.json for
`crusader-figure`, and figures.json describing them. Run textures.py (and fetch.sh) first.
"""

import json
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
import numpy as np

import drape
import kit
from body import man
from build_corners import corners
from kit import decimate, merge, occlusion, preview, reset
from dress import ARMS, Tailor
from outfits import CLASSES, held
from textures import TILES

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../.."))
argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
opt = lambda name, default=None: argv[argv.index(name) + 1] if name in argv else default
OUT = opt("--out", os.path.join(ROOT, "crates/crusader-client/assets/figures"))
drape.STAGE, drape.LOOSE = opt("--stage"), "--loose" in argv
LODS = [(1.0, 0), (0.3, 700), (0.075, 160)]


def slug(name):
    return name.lower().replace(" ", "-")


class Glb:
    def __init__(self):
        self.bin, self.views, self.acc = bytearray(), [], []

    def add(self, a, kind, comp, target=34962, norm=False, box=False):
        while len(self.bin) % 4:
            self.bin.append(0)
        raw = a.tobytes()
        self.views.append({"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(raw), **({"target": target} if target else {})})
        self.bin += raw
        x = {"bufferView": len(self.views) - 1, "componentType": comp, "count": len(a) if kind != "SCALAR" else a.size, "type": kind}
        if norm:
            x["normalized"] = True
        if box:
            x["min"], x["max"] = [[float(q) for q in f(0)] for f in (a.min, a.max)]
        self.acc.append(x)
        return len(self.acc) - 1


def write(path, body, lods):
    g = Glb()
    names = sorted({p.mat for ps in lods for p in ps})
    materials = [{"name": n, "pbrMetallicRoughness": {"metallicFactor": 0 if n in ("skin", "eye", "livery", "void") else 1}} for n in names]
    meshes, nodes = [], []
    for level, ps in enumerate(lods):
        prims = []
        for name in names:
            parts = [corners(p) for p in ps if p.mat == name]
            if not parts:
                continue
            base, idx = 0, []
            for q in parts:
                idx.append(q["i"] + base)
                base += len(q["p"])
            cat = lambda k: np.concatenate([q[k] for q in parts])
            weights = np.round(cat("w") * 255).astype(int)
            weights[:, 0] += 255 - weights.sum(1)
            index = np.concatenate(idx).ravel()
            small = base < 65536
            prims.append({
                "attributes": {
                    "POSITION": g.add(cat("p"), "VEC3", 5126, box=True),
                    "NORMAL": g.add(np.c_[np.round(cat("n") * 127), np.zeros(base)].astype("<i1"), "VEC3", 5120, norm=True),
                    "TEXCOORD_0": g.add(cat("t"), "VEC2", 5126),
                    "COLOR_0": g.add(np.round(cat("c") * 65535).astype("<u2"), "VEC4", 5123, norm=True),
                    "JOINTS_0": g.add(cat("j"), "VEC4", 5121),
                    "WEIGHTS_0": g.add(weights.astype("<u1"), "VEC4", 5121, norm=True),
                },
                "indices": g.add(index.astype("<u2" if small else "<u4"), "SCALAR", 5123 if small else 5125, 34963),
                "material": names.index(name),
            })
            g.views[g.acc[prims[-1]["attributes"]["NORMAL"]]["bufferView"]]["byteStride"] = 4
        meshes.append({"name": f"lod{level}", "primitives": prims})
    J = len(body.names)
    for n, parent, r in zip(body.names, body.parents, body.rest):
        at = r - (body.rest[parent] if parent >= 0 else 0)
        nodes.append({"name": n, "translation": [float(x) for x in at]})
    for k, parent in enumerate(body.parents):
        if parent >= 0:
            nodes[parent].setdefault("children", []).append(k)
    inverse = np.tile(np.eye(4), (J, 1, 1))
    inverse[:, 3, :3] = -body.rest
    ibm = g.add(inverse.reshape(J, 16).astype("<f4"), "MAT4", 5126, None)
    roots = [k for k, q in enumerate(body.parents) if q < 0]
    for level in range(len(meshes)):
        nodes.append({"name": f"lod{level}", "mesh": level, "skin": 0})
        roots.append(len(nodes) - 1)
    doc = {
        "asset": {"version": "2.0", "generator": "Crusader art/figures"},
        "scene": 0, "scenes": [{"nodes": roots}], "nodes": nodes, "meshes": meshes, "materials": materials,
        "skins": [{"joints": list(range(J)), "inverseBindMatrices": ibm, "skeleton": 0}],
        "accessors": g.acc, "bufferViews": g.views, "buffers": [{"byteLength": len(g.bin)}],
    }
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    data = bytes(g.bin) + b"\0" * (-len(g.bin) % 4)
    with open(path, "wb") as f:
        f.write(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(data)))
        f.write(struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(data), 0x004E4942) + data)


def triangles(ps):
    return sum(len(f) - 2 for p in ps for f in p.f)


def hide(worn):
    """Leaves out what later layers cover on the trunk, arms and head: it would only poke through.
    Below the waist cloth swings, so everything stays."""
    out = []
    for i, p in enumerate(worn):
        covers = [q for q in worn[i + 1:] if len(q.f) > 350 and q.mat != "void"]
        if not covers or p.mat in ("steel", "eye", "void"):
            out.append(p)
            continue
        q = Tailor.strip(None, p, *covers, low=1.0)
        if q.f:
            out.append(q)
    return out


def thinner(pieces, ratio, floor):
    """The figure for a distance: every material joined, then simplified."""
    out = []
    for p in pieces:
        n = triangles([p])
        if ratio < 0.2 and p.mat in ("void", "eye"):
            continue
        q = p.copy()
        q.color, keep = np.c_[q.color] * 1.0, q.ao
        q.color = q.color * (keep[:, None] if keep is not None else 1)
        q.ao = None
        k = min(1.0, max(ratio * p.detail, min(1, 12 / max(n, 1))))
        out.append(decimate(q, k))
    return out


def materials(name):
    """A game material in Blender, for previews."""
    m = bpy.data.materials.get("m." + name)
    if m:
        return m
    m = bpy.data.materials.new("m." + name)
    m.use_nodes = True
    t = m.node_tree
    bs = next(n for n in t.nodes if n.type == "BSDF_PRINCIPLED")
    tint = t.nodes.new("ShaderNodeVertexColor")
    tint.layer_name = "tint"
    base = name.split(":")[0]
    if name == "void":
        bs.inputs["Base Color"].default_value = (0.004, 0.004, 0.004, 1)
        return m

    def image(path, data):
        n = t.nodes.new("ShaderNodeTexImage")
        n.image = bpy.data.images.load(path, check_existing=True)
        if data:
            n.image.colorspace_settings.name = "Non-Color"
        if base in TILES:
            uv, sc = t.nodes.new("ShaderNodeUVMap"), t.nodes.new("ShaderNodeMapping")
            uv.uv_map = "uv"
            sc.inputs["Scale"].default_value = (1 / TILES[base],) * 3
            t.links.new(uv.outputs[0], sc.inputs[0])
            t.links.new(sc.outputs[0], n.inputs[0])
        return n

    file = {"livery": f"livery-{name.split(':')[-1]}", "skin": "skin", "eye": "eye"}.get(base, base)
    path = os.path.join(OUT, file + ".webp")
    if os.path.exists(path):
        mul = t.nodes.new("ShaderNodeMix")
        mul.data_type, mul.blend_type = "RGBA", "MULTIPLY"
        mul.inputs[0].default_value = 1
        t.links.new(image(path, False).outputs[0], mul.inputs[6])
        t.links.new(tint.outputs[0], mul.inputs[7])
        t.links.new(mul.outputs[2], bs.inputs["Base Color"])
    else:
        t.links.new(tint.outputs[0], bs.inputs["Base Color"])
    bs.inputs["Roughness"].default_value = {"skin": 0.55, "eye": 0.12}.get(base, 0.85)
    if base in TILES:
        orm = t.nodes.new("ShaderNodeSeparateColor")
        t.links.new(image(os.path.join(OUT, base + "_r.webp"), True).outputs[0], orm.inputs[0])
        t.links.new(orm.outputs[1], bs.inputs["Roughness"])
        t.links.new(orm.outputs[2], bs.inputs["Metallic"])
        nm = t.nodes.new("ShaderNodeNormalMap")
        nm.uv_map = "uv"
        t.links.new(image(os.path.join(OUT, base + "_n.webp"), True).outputs[0], nm.inputs["Color"])
        t.links.new(nm.outputs[0], bs.inputs["Normal"])
    return m


def main():
    reset()
    os.makedirs(OUT, exist_ok=True)
    body = man()
    body.save(os.path.join(OUT, "skeleton.json"))
    arms = os.path.join(OUT, "arms")
    os.makedirs(arms, exist_ok=True)
    for name, make in ({} if drape.STAGE else ARMS).items():
        pieces = held(body, "weapon", make())
        for p in pieces:
            p.ao = np.ones(len(p.v))
        write(os.path.join(arms, name + ".glb"), body, [pieces, pieces, thinner(pieces, 0.35, 0)])
        print("arm", name, triangles(pieces))
        if opt("--preview"):
            os.makedirs(opt("--preview"), exist_ok=True)
            at = body.rest[body.index["weapon"]]
            preview(pieces, os.path.join(opt("--preview"), f"arm-{name}.png"), materials, views=[(40, 10)], look=(at[0], at[1] + 0.35, at[2]), dist=2.6, size=(420, 700), samples=20, ground=False)
    if "--arms" in argv:
        return
    only = opt("--only")
    table = {}
    for name, make in CLASSES.items():
        if only and name not in only.split(","):
            continue
        start = time.time()
        pieces = make(body)
        if drape.STAGE:
            continue
        worn = [p for p in pieces if not getattr(p, "held", False)]
        worn = hide(sorted(worn, key=lambda p: p.mat not in ("skin", "eye", "hair")))
        arms = [p for p in pieces if getattr(p, "held", False)]
        fast = "--fast" in argv
        occlusion(worn, 12 if fast else 40)
        for p in arms:
            p.ao = np.ones(len(p.v))
        pieces = worn + arms
        for p in pieces:
            p.held = getattr(p, "held", False)
        print(name, triangles(pieces), "triangles", {p.mat: 0 for p in pieces}.keys(), f"{time.time() - start:.1f}s")
        shots = opt("--preview")
        if shots:
            os.makedirs(shots, exist_ok=True)
            shown = []
            for p in pieces:
                q = p.copy()
                if q.mat == "livery":
                    q.mat = "livery:" + slug(name)
                if p.held:
                    # Beside the figure, where they can be seen.
                    q.v = q.v + (0.32, 0, 0) if q.v[:, 0].mean() > 0 else q.v - (0.3, 0, 0)
                shown.append(q)
            views = [tuple(map(float, v.split(","))) for v in opt("--views", "25,8 205,8").split()]
            preview(shown, os.path.join(shots, slug(name) + ".png"), materials, views=views,
                    dist=float(opt("--dist", "3.6")), look=tuple(map(float, opt("--look", "0,0.9,0").split(","))),
                    samples=int(opt("--samples", "32")), size=(1000, 1100), lens=float(opt("--lens", "55")))
        if not fast:
            lods = [pieces] + [thinner(pieces, r, f) for r, f in LODS[1:]]
            write(os.path.join(OUT, slug(name) + ".glb"), body, lods)
            table[name] = {"file": slug(name) + ".glb", "triangles": [triangles(x) for x in lods]}
            print("  lods", table[name]["triangles"], os.path.getsize(os.path.join(OUT, slug(name) + ".glb")) // 1024, "KB")
    if not only and table:
        json.dump(table, open(os.path.join(OUT, "figures.json"), "w"), indent=1)


main()
