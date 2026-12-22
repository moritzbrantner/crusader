"""The warhorse: blender -b --python art/figures/horse.py -- IN.glb OUT.glb [PREVIEW.png]

IN is the greyhaven horse (CC0; rig, gaits and tack) unpacked by `gltf-transform copy`. Its faceted
body is welded, rounded and given a coat; a caparison for the knights' chargers is cut to it. The
skeleton, clips and tack stay as they are.
"""

import json
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np

import dress as d
from build_corners import corners
from kit import TAU, Piece, Surface, ease, grid, merge, occlusion, preview, reset, srgb, subdivide, thicken
from textures import TILES

args = sys.argv[sys.argv.index("--") + 1:]
SIZES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def read(path):
    data = open(path, "rb").read()
    n = struct.unpack("<I", data[12:16])[0]
    return json.loads(data[20:20 + n]), bytearray(data[28 + n:])


def array(doc, blob, k):
    a = doc["accessors"][k]
    v = doc["bufferViews"][a["bufferView"]]
    w, t = WIDTH[a["type"]], np.dtype(SIZES[a["componentType"]])
    start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    step = v.get("byteStride", w * t.itemsize)
    rows = np.ndarray((a["count"], w), t, bytes(blob), start, (step, t.itemsize)).copy()
    if a.get("normalized"):
        return rows / float(np.iinfo(t).max)
    return rows


doc, blob = read(args[0])
mesh_at = next(i for i, m in enumerate(doc["meshes"]) if m["name"] == "Horse")
node = next(n for n in doc["nodes"] if n.get("mesh") == mesh_at)
skin = doc["skins"][node["skin"]]
inverse = array(doc, blob, skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
J = len(skin["joints"])

# Where every joint rests, to bring the mesh into the scene and back.
world = {}


def walk(i, m):
    n = doc["nodes"][i]
    t, r, s = n.get("translation", [0, 0, 0]), n.get("rotation", [0, 0, 0, 1]), n.get("scale", [1, 1, 1])
    x, y, z, w = r
    R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                  [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                  [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
    local = np.eye(4)
    local[:3, :3], local[:3, 3] = R * s, t
    world[i] = m @ local
    for c in n.get("children", []):
        walk(c, world[i])


for root in doc["scenes"][0]["nodes"]:
    walk(root, np.eye(4))
rest = np.array([world[j] @ inverse[k] for k, j in enumerate(skin["joints"])])

COAT = {"Main": srgb(0x7A4A2A), "Main_Dark": srgb(0x3A2417), "Main_Light": srgb(0x8A6142), "Muzzle": srgb(0x3B2A22),
        "Hair": srgb(0x17110E), "Hooves": srgb(0x2B2522), "Eye_Black": srgb(0x080606), "Eye_White": srgb(0x0C0808)}
v, f, w, c, soft = [], [], [], [], []
for p in doc["meshes"][mesh_at]["primitives"]:
    at = p["attributes"]
    pos, joints, weights = (array(doc, blob, at[k]) for k in ("POSITION", "JOINTS_0", "WEIGHTS_0"))
    ww = np.zeros((len(pos), J))
    np.add.at(ww, (np.arange(len(pos))[:, None], joints.astype(int)), weights)
    ww /= ww.sum(1, keepdims=True)
    m = np.einsum("nj,jab->nab", ww, rest)
    pos = np.einsum("nab,nb->na", m, np.c_[pos, np.ones(len(pos))])[:, :3]
    n = sum(map(len, v))
    tris = array(doc, blob, p["indices"]).reshape(-1, 3).astype(int) + n
    name = doc["materials"][p["material"]]["name"]
    v.append(pos)
    w.append(ww)
    f += tris.tolist()
    c += [name] * len(tris)
v, w = np.concatenate(v), np.concatenate(w)

# Weld the facets into one skin.
key = {}
back = np.empty(len(v), int)
first = []
for i, x in enumerate(np.round(v, 4)):
    k = tuple(x)
    if k not in key:
        key[k] = len(first)
        first.append(i)
    back[i] = key[k]
faces, names, seen = [], [], set()
for t, name in zip(f, c):
    t = [back[i] for i in t]
    if len(set(t)) == 3 and tuple(sorted(t)) not in seen:
        seen.add(tuple(sorted(t)))
        faces.append(t)
        names.append(name)
v, w = v[first], w[first]
tint = np.zeros((len(v), 3))
count = np.zeros(len(v))
for t, name in zip(faces, names):
    tint[t] += COAT[name]
    count[t] += 1
tint /= np.maximum(count, 1)[:, None]
horse = Piece(v, faces, w, None, tint, "hair", 75)
print("welded", len(v), len(faces))
reset()
horse = subdivide(horse, 1)
print("rounded", len(horse.v), sum(len(x) - 2 for x in horse.f))
# Lighter below and inside the legs, darker along the back and down the legs.
y = horse.v[:, 1]
n = horse.normals()
shade = 1 + 0.35 * np.clip(-n[:, 1], 0, 1) * (y > 0.8) - 0.2 * np.clip(n[:, 1], 0, 1)
legs = ease((0.72 - y) / 0.35)[:, None]
horse.color = horse.color * shade[:, None] * (1 - 0.55 * legs)


def coat_uv(p):
    """Hair runs back along the body and down the legs."""
    tile = 1.0
    p.uv = []
    normal = p.normals()
    for x in p.f:
        q = p.v[x]
        m = normal[x].mean(0)
        if q[:, 1].mean() < 0.95:
            u = np.arctan2(m[0], m[2]) * 0.09 + (q[:, 0] * m[2] - q[:, 2] * m[0])
            p.uv.append(np.c_[u, q[:, 1]])
        else:
            p.uv.append(np.c_[q[:, 1] + 0.6 * q[:, 0] * np.sign(m[1] + 1e-6), q[:, 2]])
    return p


coat_uv(horse)
body = Surface(horse.v, horse.f, horse.w)

# --- The caparison -------------------------------------------------------------------------------
joints = [doc["nodes"][j]["name"] for j in skin["joints"]]
leg = np.array([any(k in j for k in ("Leg", "Foot", "Shoulder", "Hoof", "Knee", "Hand", "Arm")) for j in joints])
trunk = w[:, ~leg]
print([j for j, l in zip(joints, leg) if not l][:20])


def cloth(z0, z1, hem, rows=15, columns=26, gap=0.03, seed=1, front=False):
    """Hangs over the back between two stations along the horse, open underneath."""
    r = np.random.default_rng(seed)
    ph = r.uniform(0, TAU, 4)
    zs = np.linspace(z0, z1, columns)
    out = []
    for side in (-1, 1):
        half = []
        for i in range(rows + 1):
            t = i / rows
            line = []
            for z in zs:
                # Over the topline, out to the widest, and straight down with folds.
                top = body.ray((0, 1.15, z), (0, 1, 0), 1.0)
                top = 1.15 + (top if top else 0.35)
                a = min(t / 0.45, 1) * np.pi / 2
                widths = [body.ray((0, h, z), (side, 0, 0), 0.7) or 0.12 for h in (1.0, 1.15, 1.3)]
                wide = max(widths) + gap
                if t < 0.45:
                    dirn = (side * np.sin(a), np.cos(a), 0)
                    k = body.ray((0, 1.12, z), dirn, 0.9) or 0.3
                    x, yy = side * np.sin(a) * (k + gap), 1.12 + np.cos(a) * (k + gap)
                else:
                    s = (t - 0.45) / 0.55
                    fold = np.sin(z * 17 + ph[0] + 0.8 * np.sin(z * 5 + ph[1])) * 0.045 * s + np.sin(z * 31 + ph[2]) * 0.014 * s
                    x, yy = side * (wide + 0.05 * s + fold), 1.12 + (hem - 1.12) * s
                line.append([x, yy, z])
            half.append(line)
        out.append(half if side == 1 else half)
    left, right = out[0][::-1], out[1][1:]
    sheet = [np.array(q) for q in left + right]
    p = grid(sheet, closed=False, mat="livery")
    p = d.orient_out(p, np.array([0, 1.0, (z0 + z1) / 2]))
    span = z1 - z0
    p.uv = [np.c_[0.5 + 0.5 * (p.v[x][:, 2] - z0) / span, 0.42 + 0.56 * np.clip((p.v[x][:, 1] - 0.4) / 1.5, 0, 1)] for x in p.f]
    near = body.weights(p.v, 10, 1)
    near[:, leg] = 0
    near += 1e-6 * (~leg)
    p.w = near / near.sum(1, keepdims=True)
    p.smooth(1, 0.4, p.border())
    p.sharp = 80
    return thicken(p, 0.006)


lo, hi = horse.v[:, 2].min(), horse.v[:, 2].max()
print("length", lo, hi, "height", horse.v[:, 1].max())
rump = cloth(-0.86, -0.36, 0.5, seed=2)
chest = cloth(0.02, 0.5, 0.52, seed=5)
trapper = [rump, chest]
occlusion([horse] + trapper, 32, 0.6)
occlusion([horse], 32, 0.6)
print("trapper", sum(len(x) - 2 for p in trapper for x in p.f))

# --- Back into the file --------------------------------------------------------------------------
def corners(p):
    from build_corners import corners as cut

    return cut(p)


back_to = np.linalg.inv(rest)


def add(a, kind, comp, norm=False, target=34962):
    while len(blob) % 4:
        blob.append(0)
    raw = a.tobytes()
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(raw), "target": target})
    blob.extend(raw)
    x = {"bufferView": len(doc["bufferViews"]) - 1, "componentType": comp, "count": a.size if kind == "SCALAR" else len(a), "type": kind}
    if norm:
        x["normalized"] = True
    if kind == "VEC3" and comp == 5126:
        x["min"], x["max"] = [float(q) for q in a.min(0)], [float(q) for q in a.max(0)]
    doc["accessors"].append(x)
    return len(doc["accessors"]) - 1


def primitive(ps, material):
    parts = [corners(p) for p in ps]
    base, idx = 0, []
    for q in parts:
        idx.append(q["i"] + base)
        base += len(q["p"])
    cat = lambda k: np.concatenate([q[k] for q in parts])
    jj, wt = cat("j").astype(int), cat("w")
    m = np.einsum("nk,nkab->nab", wt, back_to[jj])
    pos = np.einsum("nab,nb->na", m, np.c_[cat("p"), np.ones(base)])[:, :3].astype("<f4")
    nor = np.einsum("nab,nb->na", m[:, :3, :3], cat("n"))
    nor = (nor / np.linalg.norm(nor, axis=1, keepdims=True)).astype("<f4")
    q = np.round(wt * 255).astype(int)
    q[:, 0] += 255 - q.sum(1)
    return {
        "attributes": {
            "POSITION": add(pos, "VEC3", 5126), "NORMAL": add(nor, "VEC3", 5126),
            "TEXCOORD_0": add(cat("t").astype("<f4"), "VEC2", 5126),
            "COLOR_0": add(np.round(cat("c") * 65535).astype("<u2"), "VEC4", 5123, True),
            "JOINTS_0": add(jj.astype("<u1"), "VEC4", 5121), "WEIGHTS_0": add(q.astype("<u1"), "VEC4", 5121, True),
        },
        "indices": add(np.concatenate(idx).ravel().astype("<u4"), "SCALAR", 5125, target=34963),
        "material": material,
    }


names = {m["name"]: i for i, m in enumerate(doc["materials"])}
for m in ("coat", "caparison"):
    doc["materials"].append({"name": m, "doubleSided": m == "caparison"})
    names[m] = len(doc["materials"]) - 1
doc["meshes"][mesh_at]["primitives"] = [primitive([horse], names["coat"])]
doc["meshes"].append({"name": "Caparison", "primitives": [primitive(trapper, names["caparison"])]})
doc["nodes"].append({"name": "Caparison", "mesh": len(doc["meshes"]) - 1, "skin": node["skin"]})
holder = next((n for n in doc["nodes"] if doc["nodes"].index(node) in n.get("children", [])), None)
if holder:
    holder["children"].append(len(doc["nodes"]) - 1)
else:
    doc["scenes"][0]["nodes"].append(len(doc["nodes"]) - 1)
doc["buffers"] = [{"byteLength": len(blob) + (-len(blob) % 4)}]
text = json.dumps(doc, separators=(",", ":")).encode()
text += b" " * (-len(text) % 4)
blob += b"\0" * (-len(blob) % 4)
with open(args[1], "wb") as out:
    out.write(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(blob)))
    out.write(struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(blob), 0x004E4942) + bytes(blob))
print("wrote", args[1], os.path.getsize(args[1]))
if len(args) > 2:
    def plain(name):
        import bpy

        m = bpy.data.materials.new(name)
        m.use_nodes = True
        t = m.node_tree
        bs = next(n for n in t.nodes if n.type == "BSDF_PRINCIPLED")
        a = t.nodes.new("ShaderNodeVertexColor")
        a.layer_name = "tint"
        t.links.new(a.outputs[0], bs.inputs["Base Color"])
        bs.inputs["Roughness"].default_value = 0.6
        return m

    # The preview looks along -z; the horse faces +z.
    for p in [horse] + trapper:
        p.v = p.v * (-1, 1, -1)
    preview([horse] + trapper, args[2], plain, views=[(60, 8), (20, 8)], look=(0, 1.0, 0), dist=5.2, size=(1000, 800), samples=24)
