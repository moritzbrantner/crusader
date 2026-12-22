"""Mesh building, occlusion baking and glTF export for the scenery kit. Runs inside Blender.

Pieces are modelled in game space: metres, y up, props facing +z. Each corner carries a uv in
metres, a tint (rgb, multiplied by baked occlusion) and a surface id in alpha: the layer in
the surface texture array, plus DYE where an instance's heraldic colour replaces the tint.
"""

import json
import math
import struct

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils import noise as mnoise
from mathutils.bvhtree import BVHTree

LAYERS = "ashlar smallstone basalt rubble plaster mudbrick planks timber canvas straw iron rock clay roof bark palmbark".split()
LAYER = {n: i for i, n in enumerate(LAYERS)}
DYE = 64
TAU = math.tau


def fbm(p, octaves=3):
    s, a, q = 0.0, 0.5, Vector(p)
    for _ in range(octaves):
        s += a * mnoise.noise(q)
        q = q * 2.03 + Vector((7.1, 3.7, 1.3))
        a *= 0.5
    return s


class Piece:
    def __init__(self, seed=0):
        self.v, self.f = [], []
        self.rng = np.random.default_rng(seed)
        self.m = Matrix.Identity(4)
        self.card_faces = []

    def u(self, a, b):
        return float(self.rng.uniform(a, b))

    # ---- primitives ---------------------------------------------------------------------
    def add(self, verts, faces, layer, tint=(1, 1, 1), dye=False):
        """faces: (indices, uvs)."""
        base = len(self.v)
        self.v += [self.m @ Vector(p) for p in verts]
        flip = self.m.determinant() < 0
        for idx, uvs in faces:
            t = tint(sum((Vector(verts[i]) for i in idx), Vector()) / len(idx)) if callable(tint) else tint
            idx = [base + i for i in idx]
            uvs = list(uvs)
            if flip:
                idx.reverse()
                uvs.reverse()
            self.f.append((idx, uvs, LAYER[layer] + (DYE if dye else 0), t))

    def box(self, size, at=(0, 0, 0), rot=None, layer="timber", tint=(1, 1, 1), bevel=0.012, dye=False):
        """A chamfered board or block; the grain runs along its longest side."""
        hx, hy, hz = (max(1e-3, s / 2) for s in size)
        b = min(bevel, hx * 0.6, hy * 0.6, hz * 0.6)
        m = Matrix.Translation(at) @ (rot.to_matrix().to_4x4() if rot is not None and not isinstance(rot, Matrix) else (rot or Matrix.Identity(4)))
        h = (hx, hy, hz)
        long = max(range(3), key=lambda k: h[k])
        ou, ov = self.u(0, 5), self.u(0, 5)
        verts, faces, slot = [], [], {}
        for ax in range(3):
            o1, o2 = (ax + 1) % 3, (ax + 2) % 3
            for s in (-1, 1):
                quad = []
                for a, c in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                    p = [0, 0, 0]
                    p[ax], p[o1], p[o2] = s * h[ax], a * (h[o1] - b), c * (h[o2] - b)
                    key = (ax, s, a, c)
                    slot[key] = len(verts)
                    verts.append(p)
                    uv = (p[o2], p[o1]) if o1 == long else (p[o1], p[o2])
                    if ax == long:
                        uv = (p[o1], p[o2])
                    quad.append((slot[key], (uv[0] + ou + ax * 0.37, uv[1] + ov)))
                if s < 0:
                    quad.reverse()
                faces.append(([q[0] for q in quad], [q[1] for q in quad]))

        def corner(sx, sy, sz):
            return slot[(0, sx, sy, sz)], slot[(1, sy, sz, sx)], slot[(2, sz, sx, sy)]

        if b > 1e-4:
            uv0 = (ou, ov)
            for ax in range(3):
                o1, o2 = (ax + 1) % 3, (ax + 2) % 3
                for a in (-1, 1):
                    for c in (-1, 1):
                        def at_(end):
                            s = [0, 0, 0]
                            s[ax], s[o1], s[o2] = end, a, c
                            t = corner(*s)
                            return t[o1], t[o2]
                        (p1, p2), (q1, q2) = at_(-1), at_(1)
                        idx = [p1, p2, q2, q1]
                        L = h[ax] * 2
                        uvs = [uv0, (ou + b, ov), (ou + b, ov + L), (ou, ov + L)]
                        n = (Vector(verts[p2]) - Vector(verts[p1])).cross(Vector(verts[q1]) - Vector(verts[p1]))
                        if n.dot(Vector(verts[p1])) < 0:
                            idx.reverse()
                            uvs.reverse()
                        faces.append((idx, uvs))
            for sx in (-1, 1):
                for sy in (-1, 1):
                    for sz in (-1, 1):
                        idx = list(corner(sx, sy, sz))
                        n = (Vector(verts[idx[1]]) - Vector(verts[idx[0]])).cross(Vector(verts[idx[2]]) - Vector(verts[idx[0]]))
                        if n.dot(Vector((sx, sy, sz))) < 0:
                            idx.reverse()
                        faces.append((idx, [uv0, uv0, uv0]))
        keep = self.m
        self.m = keep @ m
        self.add(verts, faces, layer, tint, dye)
        self.m = keep

    def beam(self, a, b, w, h=None, layer="timber", tint=(1, 1, 1), bevel=0.015, roll=0.0, dye=False):
        """A squared timber from a to b."""
        a, b = Vector(a), Vector(b)
        d = b - a
        q = Vector((0, 1, 0)).rotation_difference(d.normalized())
        m = Matrix.Translation((a + b) / 2) @ q.to_matrix().to_4x4() @ Matrix.Rotation(roll, 4, "Y")
        keep = self.m
        self.m = keep @ m
        self.box((w, d.length, h or w), layer=layer, tint=tint, bevel=bevel, dye=dye)
        self.m = keep

    def tube(self, path, radii, sides=8, layer="timber", tint=(1, 1, 1), caps=True, rough=0.0, dye=False, wrap=None):
        """A swept round member. uv runs round (metres) and along the path."""
        path = [Vector(p) for p in path]
        n = len(path)
        if not hasattr(radii, "__len__"):
            radii = [radii] * n
        girth = wrap or TAU * max(radii)
        ou, ov = self.u(0, 5), self.u(0, 5)
        verts, faces = [], []
        d = (path[1] - path[0]).normalized()
        side = d.cross(Vector((0.3, 0.1, 1)) if abs(d.y) > 0.8 else Vector((0, 1, 0))).normalized()
        along = 0.0
        vs = []
        for i, p in enumerate(path):
            t = (path[min(i + 1, n - 1)] - path[max(i - 1, 0)]).normalized()
            side = (side - t * side.dot(t)).normalized()
            up = t.cross(side)
            if i:
                along += (p - path[i - 1]).length
            vs.append(along + ov)
            for k in range(sides):
                a = TAU * k / sides
                r = radii[i]
                if rough:
                    r *= 1 + rough * fbm((math.cos(a) * 1.7 + ou, along * 1.6, math.sin(a) * 1.7), 2) * 2
                verts.append(p + (side * math.cos(a) + up * math.sin(a)) * r)
        for i in range(n - 1):
            for k in range(sides):
                k1 = (k + 1) % sides
                u0, u1 = ou + girth * k / sides, ou + girth * (k + 1) / sides
                faces.append((
                    [i * sides + k, i * sides + k1, (i + 1) * sides + k1, (i + 1) * sides + k],
                    [(u0, vs[i]), (u1, vs[i]), (u1, vs[i + 1]), (u0, vs[i + 1])],
                ))
        if caps:
            for i, order in ((0, -1), (n - 1, 1)):
                if radii[i] < 0.004:
                    continue
                idx = [i * sides + k for k in range(sides)][::order]
                uvs = [(ou + math.cos(TAU * k / sides) * radii[i], ov + math.sin(TAU * k / sides) * radii[i]) for k in range(sides)][::order]
                faces.append((idx, uvs))
        self.add(verts, faces, layer, tint, dye)

    def rope(self, a, b, sag=0.05, r=0.011, n=5, sides=4, tint=(0.72, 0.62, 0.45)):
        a, b = Vector(a), Vector(b)
        self.tube([a.lerp(b, i / n) - Vector((0, sag * 4 * (i / n) * (1 - i / n), 0)) for i in range(n + 1)], r, sides, "straw", tint, caps=False)

    def lathe(self, profile, sides=16, layer="clay", tint=(1, 1, 1), at=(0, 0, 0), wobble=0.0, dye=False):
        """Turned from (radius, y) pairs, bottom to top."""
        verts, faces = [], []
        ou = self.u(0, 5)
        lens = [0.0]
        for (r0, y0), (r1, y1) in zip(profile, profile[1:]):
            lens.append(lens[-1] + math.hypot(r1 - r0, y1 - y0))
        girth = TAU * max(r for r, _ in profile)
        for r, y in profile:
            for k in range(sides):
                a = TAU * k / sides
                w = 1 + wobble * math.sin(a * 2 + ou)
                verts.append((at[0] + r * w * math.sin(a), at[1] + y, at[2] + r * w * math.cos(a)))
        for i in range(len(profile) - 1):
            for k in range(sides):
                k1 = (k + 1) % sides
                u0, u1 = ou + girth * k / sides, ou + girth * (k + 1) / sides
                faces.append((
                    [i * sides + k, i * sides + k1, (i + 1) * sides + k1, (i + 1) * sides + k],
                    [(u0, lens[i]), (u1, lens[i]), (u1, lens[i + 1]), (u0, lens[i + 1])],
                ))
        self.add(verts, faces, layer, tint, dye)

    def sheet(self, fn, nu, nv, layer="canvas", tint=(1, 1, 1), dye=None, uv=None, skip=None, flip=False):
        """A grid surface fn(u, v) over the unit square; dye(i, j) and skip(i, j) choose cells."""
        pts = [Vector(fn(i / nu, j / nv)) for j in range(nv + 1) for i in range(nu + 1)]
        w = nu + 1
        lu = [0.0]
        for i in range(nu):
            lu.append(lu[-1] + max((pts[j * w + i + 1] - pts[j * w + i]).length for j in (0, nv)))
        lv = [0.0]
        for j in range(nv):
            lv.append(lv[-1] + (pts[(j + 1) * w + nu // 2] - pts[j * w + nu // 2]).length)
        plain, dyed = [], []
        for j in range(nv):
            for i in range(nu):
                if skip and skip(i, j):
                    continue
                idx = [j * w + i, j * w + i + 1, (j + 1) * w + i + 1, (j + 1) * w + i]
                uvs = [(lu[i], lv[j]), (lu[i + 1], lv[j]), (lu[i + 1], lv[j + 1]), (lu[i], lv[j + 1])]
                if uv:
                    uvs = [uv(a / nu, b / nv) for a, b in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
                if flip:
                    idx.reverse()
                    uvs.reverse()
                (dyed if dye and dye(i, j) else plain).append((idx, uvs))
        if dyed:
            # One vertex set keeps stripes welded for smooth shading.
            base = len(self.v)
            self.add(pts, plain, layer, tint, False)
            for idx, uvs in dyed:
                idx = [base + i for i in idx]
                self.f.append((idx, uvs, LAYER[layer] + DYE, tint(sum((self.v[i] for i in idx), Vector()) / 4) if callable(tint) else tint))
        else:
            self.add(pts, plain, layer, tint, False)

    def card(self, foot, up, size, cell, face=None, normal_from=None, bend=0.15, tint=(1, 1, 1), sway=1.0, rows=2, span=1, aspect=1.0):
        """A leaf card: foot of the sprig, its direction, height, atlas cell (column, row)."""
        foot, up = Vector(foot), Vector(up).normalized()
        face = Vector(face) if face is not None else Vector(self.rng.normal(size=3))
        side = up.cross(face)
        if side.length < 0.05:
            side = up.cross(Vector((1, 0.2, 0.3)))
        side.normalize()
        out = side.cross(up)
        w = size * span * aspect / 2
        verts = []
        for j in range(rows + 1):
            t = j / rows
            c = foot + up * size * t - out * bend * size * t * t
            for s in (-1, 1):
                verts.append(c + side * w * s)
        c0, r0 = cell
        e = 0.004
        u0, u1 = c0 / 4 + e, (c0 + span) / 4 - e
        v1, v0 = r0 / 4 + e, (r0 + 1) / 4 - e * 0.4
        base = len(self.v)
        self.v += [self.m @ p for p in verts]
        for j in range(rows):
            idx = [base + 2 * j, base + 2 * j + 1, base + 2 * j + 3, base + 2 * j + 2]
            a, b = v0 + (v1 - v0) * j / rows, v0 + (v1 - v0) * (j + 1) / rows
            sw = [sway * j / rows, sway * j / rows, sway * (j + 1) / rows, sway * (j + 1) / rows]
            self.card_faces.append((idx, [(u0, a), (u1, a), (u1, b), (u0, b)], tint, sw, normal_from))


# ---- baking and export --------------------------------------------------------------------
def hemisphere(n):
    """Cosine-weighted directions round +z, on a Fibonacci spiral."""
    out = []
    for i in range(n):
        r = math.sqrt((i + 0.5) / n)
        a = i * 2.399963
        out.append(Vector((r * math.cos(a), r * math.sin(a), math.sqrt(max(0, 1 - r * r)))))
    return out


RAYS = hemisphere(28)


def occlusion(bvh, p, n, reach):
    q = Vector((0, 0, 1)).rotation_difference(n)
    o = p + n * 0.004
    hit = 0.0
    for r in RAYS:
        d = q @ r
        loc, _, _, dist = bvh.ray_cast(o, d, reach)
        if loc is not None:
            hit += 1 - (dist / reach) ** 0.7
    return 1 - hit / len(RAYS)


def bake(piece, smooth=42, reach=1.6, ground=True, strength=0.92):
    """Corner-normal, occluded, indexed vertex arrays: solid surfaces and leaf cards apart."""
    out = {}
    tris_all = [idx for idx, *_ in piece.f]
    if tris_all:
        verts = [tuple(v) for v in piece.v]
        me = bpy.data.meshes.new("piece")
        me.from_pydata(verts, [], tris_all)
        me.validate(verbose=False, clean_customdata=False)
        assert len(me.polygons) == len(tris_all), "degenerate faces"
        me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
        me.set_sharp_from_angle(angle=math.radians(smooth))
        me.update()
        normals = [c.vector.copy() for c in me.corner_normals]
        bverts, bfaces = list(verts), list(tris_all)
        if ground:
            k = len(bverts)
            bverts += [(-40, 0, -40), (40, 0, -40), (40, 0, 40), (-40, 0, 40)]
            bfaces.append((k, k + 1, k + 2, k + 3))
        bvh = BVHTree.FromPolygons(bverts, bfaces)
        ao, index, P, N, U, C, I = {}, {}, [], [], [], [], []
        for poly, (idx, uvs, layer, tint) in zip(me.polygons, piece.f):
            corner = []
            for li, vi, uv in zip(poly.loop_indices, idx, uvs):
                n = normals[li]
                nk = tuple(round(c, 2) for c in n)
                if (vi, nk) not in ao:
                    p = piece.v[vi]
                    # Cloth is lit from either side: the open one counts.
                    ao[(vi, nk)] = 0.45 if ground and p.y < -0.02 else max(occlusion(bvh, p, n, reach), occlusion(bvh, p, -n, reach))
                a = 1 - strength * (1 - ao[(vi, nk)])
                key = (vi, nk, round(uv[0], 4), round(uv[1], 4), layer, tuple(tint))
                if key not in index:
                    index[key] = len(P)
                    P.append(tuple(piece.v[vi]))
                    N.append(tuple(n))
                    U.append(uv)
                    C.append(tuple(min(1, max(0, t * a / 1.25)) for t in tint) + (layer / 255,))
                corner.append(index[key])
            for k in range(1, len(corner) - 1):
                I += [corner[0], corner[k], corner[k + 1]]
        bpy.data.meshes.remove(me)
        out["solid"] = (P, N, U, C, I)
    if piece.card_faces:
        P, N, U, C, I, index = [], [], [], [], [], {}
        for idx, uvs, tint, sway, centre in piece.card_faces:
            corner = []
            fn = (piece.v[idx[1]] - piece.v[idx[0]]).cross(piece.v[idx[2]] - piece.v[idx[0]]).normalized()
            for vi, uv, sw in zip(idx, uvs, sway):
                p = piece.v[vi]
                if centre is None:
                    n = Vector((fn.x * 0.35, 1, fn.z * 0.35)).normalized()
                    dark = 1.0
                else:
                    c, r = centre
                    d = p - Vector(c)
                    n = (d.normalized() + Vector((0, 0.25, 0))).normalized()
                    dark = 0.42 + 0.58 * min(1, max(0, d.length / r)) ** 1.6
                key = (vi, uv)
                if key not in index:
                    index[key] = len(P)
                    P.append(tuple(p))
                    N.append(tuple(n))
                    U.append(uv)
                    C.append(tuple(min(1, t * dark / 1.25) for t in tint) + (sw,))
                corner.append(index[key])
            I += [corner[0], corner[1], corner[2], corner[0], corner[2], corner[3]]
        out["leaf"] = (P, N, U, C, I)
    return out


class Glb:
    """A minimal glTF writer: float positions and uvs, byte normals and colours."""

    def __init__(self):
        self.bin = bytearray()
        self.doc = {
            "asset": {"version": "2.0", "generator": "crusader art/scenery/kit.py"},
            "scene": 0,
            "scenes": [{"nodes": []}],
            "nodes": [], "meshes": [], "accessors": [], "bufferViews": [],
            "materials": [
                {"name": "solid", "doubleSided": True, "pbrMetallicRoughness": {"metallicFactor": 0}},
                {"name": "leaf", "doubleSided": True, "alphaMode": "MASK", "pbrMetallicRoughness": {"metallicFactor": 0}},
            ],
        }
        self.tris = {}

    def accessor(self, a, ctype, kind, normalized=False, target=34962, bounds=False):
        view = {"buffer": 0, "byteOffset": len(self.bin), "byteLength": a.nbytes, "target": target}
        if target == 34962:
            view["byteStride"] = a.strides[0]
        self.bin += a.tobytes()
        while len(self.bin) % 4:
            self.bin.append(0)
        self.doc["bufferViews"].append(view)
        acc = {"bufferView": len(self.doc["bufferViews"]) - 1, "componentType": ctype, "count": len(a), "type": kind}
        if normalized:
            acc["normalized"] = True
        if bounds:
            acc["min"], acc["max"] = a.min(0).tolist(), a.max(0).tolist()
        self.doc["accessors"].append(acc)
        return len(self.doc["accessors"]) - 1

    def add(self, name, parts):
        prims = []
        for mat, (P, N, U, C, I) in parts.items():
            uv = np.asarray(U, np.float32)
            if mat == "solid":
                uv = uv / 64 + 0.5  # metres into 0..1, so the packer can quantise them
                assert uv.min() >= 0 and uv.max() <= 1, name
            n = np.asarray(N, np.float32)
            n4 = np.zeros((len(n), 4), np.int8)
            n4[:, :3] = np.round(np.clip(n, -1, 1) * 127)
            prims.append({
                "attributes": {
                    "POSITION": self.accessor(np.asarray(P, np.float32), 5126, "VEC3", bounds=True),
                    "NORMAL": self.accessor(n4, 5120, "VEC3", True),
                    "TEXCOORD_0": self.accessor(uv, 5126, "VEC2"),
                    "COLOR_0": self.accessor(np.uint8(np.round(np.asarray(C) * 255)), 5121, "VEC4", True),
                },
                "indices": self.accessor(np.asarray(I, np.uint16 if len(P) < 65536 else np.uint32), 5123 if len(P) < 65536 else 5125, "SCALAR", target=34963),
                "material": 0 if mat == "solid" else 1,
            })
            self.tris[name] = self.tris.get(name, 0) + len(I) // 3
        self.doc["meshes"].append({"name": name, "primitives": prims})
        self.doc["nodes"].append({"name": name, "mesh": len(self.doc["meshes"]) - 1})
        self.doc["scenes"][0]["nodes"].append(len(self.doc["nodes"]) - 1)

    def write(self, path):
        self.doc["buffers"] = [{"byteLength": len(self.bin)}]
        js = json.dumps(self.doc, separators=(",", ":")).encode()
        js += b" " * (-len(js) % 4)
        with open(path, "wb") as f:
            f.write(struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(self.bin)))
            f.write(struct.pack("<II", len(js), 0x4E4F534A) + js)
            f.write(struct.pack("<II", len(self.bin), 0x004E4942) + self.bin)
