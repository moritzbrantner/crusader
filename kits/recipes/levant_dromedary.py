"""The Levant mounts (kits/levant-mounts.md): a riding dromedary with an archer's tack, for a player who stands beside it.

The animal is original. Its game mesh is drawn here as one surface: rings along the trunk, neck and head, with the legs grown out of
holes in the flank, so shoulder and thigh stretch as skin does. The declared Python inputs are the animal animation kit's own
(docs/animal-animations.md): ``rig`` (the quadruped profile and its constraints), ``clips`` and ``behaviours`` (gaits from ``gaits``,
animal-gaits.json), ``bodies``, ``birds``, ``skins``, ``species`` (the sculpted coat) and ``bake``. The tack is a second skinned mesh
with a material of its own, so a consumer may leave it off.

The animal faces +X, +Y is its left and +Z up, in metres, at the size it ships in; the file has +Y up and the head toward +Z.
"""
import json
import math
from types import SimpleNamespace

import bpy
import numpy as np
from mathutils import Vector

MODULES = ("rig", "clips", "behaviours", "bodies", "birds", "skins", "species", "bake", "tack")
# Every clip the mount ships: standing, the gaits a rider asks for, turning, lying down for the rider to mount, and its end.
CLIPS = ("Idle", "LookAround", "Walk", "Trot", "Canter", "Gallop", "WalkBack", "WalkLeft", "WalkRight", "WalkStart", "WalkStop", "TurnLeft", "TurnRight",
         "Eat", "LieDown", "Rest", "GetUp", "Call", "Startle", "Flee", "HitLeft", "HitRight", "Death", "EarFlick", "TailSwish")
HALF = 8  # steps from the back to the belly on one side
EYE = 0.0195  # the radius of an eyeball

# The trunk, upright rings from the rump forward: x, the middle's z, up, down, half width, how much the back narrows (the hump).
TRUNK = (
    (-0.900, 1.150, 0.060, 0.080, 0.050, 0.0), (-0.865, 1.150, 0.140, 0.150, 0.130, 0.0), (-0.780, 1.150, 0.225, 0.200, 0.200, 0.08), (-0.660, 1.155, 0.280, 0.225, 0.236, 0.16),
    (-0.540, 1.155, 0.372, 0.225, 0.250, 0.28), (-0.420, 1.150, 0.525, 0.235, 0.268, 0.42), (-0.300, 1.145, 0.648, 0.260, 0.288, 0.50), (-0.170, 1.140, 0.690, 0.290, 0.300, 0.54),
    (-0.040, 1.140, 0.622, 0.315, 0.302, 0.50), (0.080, 1.140, 0.455, 0.335, 0.296, 0.40), (0.200, 1.140, 0.322, 0.348, 0.284, 0.26), (0.320, 1.145, 0.300, 0.355, 0.262, 0.22),
    (0.440, 1.150, 0.290, 0.345, 0.228, 0.20), (0.550, 1.150, 0.265, 0.300, 0.182, 0.18),
)
# The neck: the middle, how far each ring leans back from upright (degrees), up, down, half width.
NECK = (
    (0.655, 1.128, 8, 0.200, 0.225, 0.132), (0.765, 1.098, 6, 0.152, 0.168, 0.098), (0.880, 1.096, -14, 0.122, 0.132, 0.080), (0.985, 1.140, -38, 0.104, 0.112, 0.070),
    (1.070, 1.225, -56, 0.094, 0.099, 0.064), (1.130, 1.335, -68, 0.088, 0.090, 0.060), (1.168, 1.455, -74, 0.086, 0.085, 0.059), (1.196, 1.565, -64, 0.090, 0.085, 0.062),
)
# The head, from the poll to the lips.
HEAD = (
    (1.232, 1.640, -28, 0.084, 0.098, 0.072), (1.296, 1.664, 2, 0.078, 0.122, 0.082), (1.362, 1.652, 12, 0.072, 0.116, 0.079), (1.436, 1.622, 16, 0.054, 0.090, 0.058),
    (1.512, 1.596, 16, 0.046, 0.070, 0.050), (1.582, 1.576, 14, 0.052, 0.066, 0.058), (1.640, 1.558, 18, 0.052, 0.062, 0.057), (1.674, 1.540, 26, 0.034, 0.040, 0.038),
)
# The legs grow from the flank: the first trunk ring and column of a hole two by two quads wide. Then rings down to the ground:
# x, y, z, half length, half width.
LEGS = {
    "F": {"hole": (10, 5), "rings": ((0.325, 0.178, 0.880, 0.108, 0.082), (0.340, 0.182, 0.780, 0.086, 0.068), (0.362, 0.184, 0.660, 0.068, 0.056), (0.384, 0.185, 0.560, 0.058, 0.052),
          (0.396, 0.185, 0.505, 0.066, 0.060), (0.394, 0.185, 0.450, 0.064, 0.058), (0.386, 0.185, 0.390, 0.046, 0.043), (0.384, 0.185, 0.270, 0.038, 0.036), (0.384, 0.185, 0.165, 0.042, 0.040),
          (0.390, 0.185, 0.110, 0.049, 0.046), (0.412, 0.187, 0.066, 0.060, 0.060), (0.428, 0.190, 0.034, 0.092, 0.084), (0.430, 0.190, 0.000, 0.094, 0.086))},
    "H": {"hole": (3, 4), "rings": ((-0.535, 0.188, 0.900, 0.168, 0.100), (-0.560, 0.192, 0.790, 0.134, 0.084), (-0.620, 0.190, 0.690, 0.098, 0.066), (-0.690, 0.187, 0.615, 0.074, 0.054),
          (-0.728, 0.186, 0.555, 0.068, 0.052), (-0.722, 0.186, 0.490, 0.054, 0.046), (-0.704, 0.186, 0.400, 0.043, 0.039), (-0.688, 0.186, 0.280, 0.038, 0.036), (-0.680, 0.186, 0.170, 0.041, 0.039),
          (-0.674, 0.186, 0.112, 0.047, 0.044), (-0.654, 0.188, 0.066, 0.058, 0.056), (-0.640, 0.190, 0.034, 0.084, 0.076), (-0.638, 0.190, 0.000, 0.086, 0.078))},
}
# The corners of a leg's ring in the order of the hole's rim: behind and outside first, forward along the outside, back inside.
CORNERS = ((-0.74, 0.70), (0.0, 1.0), (0.74, 0.70), (1.0, 0.0), (0.74, -0.70), (0.0, -1.0), (-0.74, -0.70), (-1.0, 0.0))
TAIL = ((-0.880, 1.225, 0.034), (-0.925, 1.160, 0.026), (-0.950, 1.040, 0.018), (-0.962, 0.900, 0.017), (-0.966, 0.800, 0.030), (-0.966, 0.720, 0.026))

JOINTS = {
    "trunk": ((-0.62, 1.27), (-0.20, 1.29), (0.18, 1.25), (0.56, 1.14), (0.86, 1.095), (1.09, 1.26), (1.215, 1.615), (1.672, 1.545)),
    "F": ((0.33, 0.14, 1.29), (0.318, 0.184, 0.925), (0.398, 0.185, 0.495), (0.385, 0.185, 0.115)),
    "H": ((-0.62, 0.13, 1.25), (-0.500, 0.190, 0.905), (-0.732, 0.186, 0.560), (-0.678, 0.186, 0.115)),
    "tail": ((-0.86, 1.235), (-0.935, 1.13), (-0.958, 0.93), (-0.966, 0.70)),
    "ear": ((1.232, 0.060, 1.712), (1.198, 0.108, 1.780)),
}
# Where the rider's hips sit, his feet hang, and his hand holds the rein: before the hump, over the withers.
SEAT = Vector((0.300, 0.0, 1.500))


def validate(p, inputs):
    if type(p) is not dict or set(p) != {"schemaVersion", "textureSize", "bakeSamples"} or p["schemaVersion"] != 1:
        raise ValueError("levant_dromedary takes schemaVersion 1, textureSize and bakeSamples")
    if set(inputs) != {*MODULES, "gaits"}:
        raise ValueError(f"levant_dromedary takes the inputs {[*MODULES, 'gaits']}")


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------- the body

class Skin:
    """The left half while it is drawn: points, faces, and which points lie on the middle and are not mirrored."""

    def __init__(self):
        self.co, self.faces = [], []

    def add(self, points):
        self.co += [Vector(p) for p in points]
        return list(range(len(self.co) - len(points), len(self.co)))

    def bridge(self, a, b, closed=False):
        count = len(a)
        for i in range(count if closed else count - 1):
            j = (i + 1) % count
            self.faces.append((a[i], a[j], b[j], b[i]))

    def whole(self, name):
        """Both halves as one mesh, every face looking outward."""
        other, co = {}, list(self.co)
        for i, p in enumerate(self.co):
            if abs(p.y) < 1e-6:
                other[i] = i
            else:
                other[i] = len(co)
                co.append(Vector((p.x, -p.y, p.z)))
        faces = [tuple(f) for f in self.faces] + [tuple(other[v] for v in reversed(f)) for f in self.faces]
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata([tuple(p) for p in co], [], faces)
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        import bmesh
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(mesh)
        bm.free()
        return obj


def half_ring(x, z, lean, up, down, wide, narrow=0.0):
    """Half a ring from the back to the belly. ``lean``: nose down in degrees; ``narrow`` draws the upper half in, as a hump is."""
    a = math.radians(lean)
    top = Vector((math.sin(a), 0, math.cos(a)))
    out = []
    for k in range(HALF + 1):
        s, c = math.sin(math.pi * k / HALF), math.cos(math.pi * k / HALF)
        side = 0.0 if k in (0, HALF) else wide * s ** 0.86 * (1 - narrow * max(c, 0.0) ** 0.8)
        out.append(Vector((x, 0, z)) + top * (up if c > 0 else down) * c + Vector((0, side, 0)))
    return out


def body():
    """The dromedary's game mesh with the places of its joints and the names of its faces' regions."""
    skin = Skin()
    rows = [skin.add(half_ring(x, z, 0, up, down, wide, narrow)) for x, z, up, down, wide, narrow in TRUNK]
    rows += [skin.add(half_ring(x, z, lean, up, down, wide)) for x, z, lean, up, down, wide in (*NECK, *HEAD)]
    holes = {(r + i, k + j) for r, k in (leg["hole"] for leg in LEGS.values()) for i in range(2) for j in range(2)}
    for r in range(len(rows) - 1):
        for k in range(HALF):
            if (r, k) not in holes:
                skin.faces.append((rows[r][k], rows[r][k + 1], rows[r + 1][k + 1], rows[r + 1][k]))
    for row, ahead in ((rows[0], -0.012), (rows[-1], 0.010)):
        middle = sum((skin.co[v] for v in row), Vector()) / len(row)
        hub = skin.add([(middle.x + ahead, 0, middle.z)])[0]
        skin.faces += [(row[k], row[k + 1], hub) for k in range(HALF)]
    for leg in LEGS.values():
        r, k = leg["hole"]
        rim = [rows[r][k], rows[r + 1][k], rows[r + 2][k], rows[r + 2][k + 1], rows[r + 2][k + 2], rows[r + 1][k + 2], rows[r][k + 2], rows[r][k + 1]]
        above = rim
        for x, y, z, long, wide in leg["rings"]:
            ring = skin.add([(x + long * u, y + wide * v, z) for u, v in CORNERS])
            skin.bridge(above, ring, True)
            above = ring
        x, y, z, _, _ = leg["rings"][-1]
        sole = skin.add([(x, y, z)])[0]
        skin.faces += [(above[i], above[(i + 1) % 8], sole) for i in range(8)]
    root, tip = (Vector(p) for p in JOINTS["ear"])
    along = (tip - root).normalized()
    wide = along.cross(Vector((0.9, 0.45, 0))).normalized()
    deep = along.cross(wide).normalized()
    above = None
    for share, w, d in ((-0.12, 0.014, 0.012), (0.35, 0.024, 0.012), (0.75, 0.021, 0.009)):
        at = root + (tip - root) * share
        ring = skin.add([at + wide * w, at + deep * d, at - wide * w, at - deep * d])
        if above:
            skin.bridge(above, ring, True)
        above = ring
    point = skin.add([tip])[0]
    skin.faces += [(above[i], above[(i + 1) % 4], point) for i in range(4)]
    obj = skin.whole("dromedary")
    tail(obj)
    eyes(obj)
    return obj


def eyes(obj):
    """An eyeball in each side of the head, a third of it showing."""
    middle, count, co, faces = eye_place(), 7, [], []
    for hand in (1, -1):
        out = Vector((0.18, 1.0, 0.10)).normalized()
        side = Vector((1, 0, 0)) - out * out.x
        side.normalize()
        up = out.cross(side)
        base = len(co)
        for a in (100, 62, 28):
            s, c = math.sin(math.radians(a)), math.cos(math.radians(a))
            co += [middle + (out * c + (side * math.cos(2 * math.pi * k / count) + up * math.sin(2 * math.pi * k / count)) * s) * EYE for k in range(count)]
        co.append(middle + out * EYE)
        rows = [[base + r * count + k for k in range(count)] for r in range(3)]
        faces += [(rows[r][k], rows[r][(k + 1) % count], rows[r + 1][(k + 1) % count], rows[r + 1][k]) for r in range(2) for k in range(count)]
        faces += [(rows[2][k], rows[2][(k + 1) % count], len(co) - 1) for k in range(count)]
        for p in co[base:]:
            p.y *= hand
        if hand > 0:  # the mirrored one turns its faces about
            faces = [face[::-1] if outward_wrong(co, face, middle) else face for face in faces]
        else:
            right = Vector((middle.x, -middle.y, middle.z))
            faces = [face[::-1] if min(face) >= base and outward_wrong(co, face, right) else face for face in faces]
    mesh = bpy.data.meshes.new("eyes")
    mesh.from_pydata([tuple(p) for p in co], [], faces)
    piece = bpy.data.objects.new("eyes", mesh)
    bpy.context.scene.collection.objects.link(piece)
    M.bake.join([obj, piece], obj.name)


def outward_wrong(co, face, middle):
    a, b, c = (co[v] for v in face[:3])
    return (b - a).cross(c - a).dot(a - middle) < 0


def eye_place():
    """The middle of the left eyeball, sunk under the skin of the brow."""
    return SHAPE.head(0.292, 62, -0.0050)


def tail(obj):
    """A thin tail with a tassel, six-sided, joined to the body's mesh as a piece of its own."""
    co, faces, count = [], [], 6
    for i, (x, z, r) in enumerate(TAIL):
        a, b = TAIL[max(i - 1, 0)], TAIL[min(i + 1, len(TAIL) - 1)]
        along = Vector((b[0] - a[0], 0, b[1] - a[1])).normalized()
        ahead = along.cross(Vector((0, 1, 0)))
        co += [Vector((x, 0, z)) + ahead * r * math.cos(2 * math.pi * k / count) + Vector((0, 1, 0)) * r * math.sin(2 * math.pi * k / count) for k in range(count)]
    for i in range(len(TAIL) - 1):
        faces += [(i * count + k, i * count + (k + 1) % count, (i + 1) * count + (k + 1) % count, (i + 1) * count + k) for k in range(count)]
    co += [Vector((TAIL[0][0] + 0.03, 0, TAIL[0][1])), Vector((TAIL[-1][0], 0, TAIL[-1][1] - 0.035))]
    faces += [((k + 1) % count, k, len(co) - 2) for k in range(count)] + [((len(TAIL) - 1) * count + k, (len(TAIL) - 1) * count + (k + 1) % count, len(co) - 1) for k in range(count)]
    mesh = bpy.data.meshes.new("tail")
    mesh.from_pydata([tuple(p) for p in co], [], faces)
    piece = bpy.data.objects.new("tail", mesh)
    bpy.context.scene.collection.objects.link(piece)
    M.bake.join([obj, piece], obj.name)


def places_of():
    middle = lambda p: Vector((p[0], 0, p[1]))
    trunk = [middle(p) for p in JOINTS["trunk"]]
    places = {name: (trunk[i], trunk[i + 1]) for i, name in enumerate(("Body", "Spine", "Chest", "Neck", "Neck2", "Neck3", "Head"))}
    behind = [middle(p) for p in JOINTS["tail"]]
    places.update({name: (behind[i], behind[i + 1]) for i, name in enumerate(("Tail", "Tail2", "Tail3"))})
    for pair in "FH":
        chain = [Vector(p) for p in JOINTS[pair]]
        toe = LEGS[pair]["rings"][-1]
        chain.append(Vector((toe[0] + toe[3], toe[1], 0)))
        places.update({f"{part}{pair}L": (chain[i], chain[i + 1]) for i, part in enumerate(("Shoulder", "Leg", "Shin", "Paw"))})
    places["EarL"] = tuple(Vector(p) for p in JOINTS["ear"])
    places["Jaw"] = (Vector((1.33, 0, 1.585)), Vector((1.63, 0, 1.525)))
    return places


def weigh(obj, places):
    """Every vertex follows its bones by where it lies along them; the skin round shoulder and hip is shared with the trunk."""
    bodies, joints = M.bodies, [name for name, _ in M.rig.QUADRUPED]
    co = bodies.coords(obj)
    held = np.zeros((len(co), len(joints)))
    trunk_names = ("Body", "Spine", "Chest", "Neck", "Neck2", "Neck3", "Head")
    trunk = bodies.share_along([places[name][0] for name in trunk_names] + [places["Head"][1]], co, 0.4)
    behind = [places["Tail"][0], places["Tail2"][0], places["Tail3"][0], places["Tail3"][1]]
    _, off = bodies.nearest_along(behind, co)
    tailed = (off < 0.045) & (co[:, 0] < -0.86) & (np.abs(co[:, 1]) < 0.036)
    limb = np.zeros(len(co))
    for pair in "FH":
        for hand, s in (("L", 1), ("R", -1)):
            chain = [Vector((p.x, p.y * s, p.z)) for p in (places[f"{part}{pair}L"][0] for part in ("Shoulder", "Leg", "Shin", "Paw"))]
            chain.append(Vector((places[f"Paw{pair}L"][1].x, places[f"Paw{pair}L"][1].y * s, 0)))
            parts = bodies.share_along(chain, co, 0.34)
            x, z = chain[1].x, chain[1].z
            near = np.hypot((co[:, 0] - x) / 0.24, np.clip(co[:, 2] - z, 0, None) / 0.30)
            share = np.clip(co[:, 1] * s / 0.05, 0, 1) * np.where(co[:, 2] < z, 1.0, 0.82 * (1 - step(0.15, 1.0, near)))
            # nothing below the elbow or the stifle is the belly's, and the belly between the legs is none of theirs
            belly = (np.abs(co[:, 1]) < 0.055) & (co[:, 2] > 0.7)
            share = np.where(belly, 0.12 * share, share) * (np.abs(co[:, 0] - x) < 0.34)
            for i, part in enumerate(("Shoulder", "Leg", "Shin", "Paw")):
                held[:, joints.index(f"{part}{pair}{hand}")] += share * parts[:, i]
            limb += share
    held /= np.maximum(limb, 1.0)[:, None]
    rest = np.clip(1 - limb, 0, 1) * ~tailed
    held[tailed] = 0
    for i, name in enumerate(trunk_names):
        held[:, joints.index(name)] += rest * trunk[:, i]
    along = bodies.share_along(behind, co)
    for i, name in enumerate(("Tail", "Tail2", "Tail3")):
        held[:, joints.index(name)] += tailed * along[:, i]
    ear = places["EarL"]
    bodies.weigh_ears(co, held, joints, ear, 0.045)
    # the lower jaw, under the line of the lips
    hinge, chin = places["Jaw"]
    ahead = np.clip((co[:, 0] - hinge.x) / (chin.x - hinge.x), 0, 1.2)
    lips = 1.590 - 0.045 * ahead
    share = step(0.0, 0.5, ahead) * step(0.0, 0.03, lips - co[:, 2]) * held[:, joints.index("Head")]
    held[:, joints.index("Head")] -= share
    held[:, joints.index("Jaw")] += share
    held /= np.maximum(held.sum(1, keepdims=True), 1e-9)
    bodies.set_weights(obj, joints, held)


def coat(c, spec):
    """A sand-coloured dromedary: woolly over the hump, the shoulders and under the throat, short and paler on the flanks and legs, its
    knees, chest and lips bare and dark."""
    c.flat("#ba9363")
    c.lay("#9d7443", step(0.1, 0.85, c.up) * step(0.55, 0.68, c.z), 0.55)
    c.lay("#d0b081", step(-0.1, -0.8, c.up) * step(0.36, 0.44, c.z), 0.7)
    woolly = np.maximum(step(0.74, 0.86, c.z) * c.on("Body", "Spine", "Chest"), c.on("Neck", "Neck2", "Neck3") * step(-0.1, 0.7, -c.up + 0.4 * c.facing))
    woolly = np.maximum(woolly, 0.8 * c.on("Head") * step(0.35, 0.8, c.up) * step(0.30, 0.10, c.muzzle))
    c.lay("#7f5a33", woolly, 0.8)
    c.lay("#a9834f", c.on("Shin", "Paw"), 0.45)
    blot = c.noise(0.16, 7, True)
    c.colour = c.colour * (1 + 0.16 * blot)[:, None]
    c.fur(0.30, 0.26)
    c.colour = c.colour * (1 + 0.34 * c.locks * woolly)[:, None]
    c.lay("#4d3520", c.on("Tail3") * step(0.42, 0.38, c.z), 0.85)
    # the shaded cheek and the pale ring round the eye
    c.lay("#8b673d", c.on("Head") * step(0.55, 0.75, c.muzzle), 0.45)
    knee, hock, chest = c.bones["ShinFL"][0], c.bones["ShinHL"][0], (0.30, 0.0, 0.405)
    c.skin("#6d5138", 0.75 * np.maximum(c.ball(knee + (0.022, 0, 0), 0.042), c.ball(hock + (0.03, 0, 0.0), 0.03)), 0.7)
    c.skin("#6a4f38", 0.85 * c.near(*chest, 0.07) * step(0.1, -0.5, c.up), 0.7)
    c.skin("#7a5a40", c.ahead(0.84, 0.97) * 0.8, 0.55)
    c.skin("#5b4532", c.on("Paw") * step(0.026, 0.012, c.z), 0.65)
    # two broad nails before each pad
    c.skin("#3a2c21", c.on("Paw") * step(0.030, 0.018, np.abs(c.z - 0.018)) * step(0.05, 0.062, c.x - np.where(c.x > 0, c.bones["PawFL"][0][0], c.bones["PawHL"][0][0])), 0.5)
    middle, skin = np.array(eye_place()) / spec["height"], 1 - c.tag("Eye")
    away = np.hypot(c.x - middle[0], c.z - middle[2])
    c.relief = c.relief + 0.0035 * c.on("Head") * skin * step(0.034, 0.014, np.hypot(c.x - middle[0], c.z - middle[2] - 0.014))
    c.lay("#d3b88c", c.on("Head") * skin * step(0.036, 0.020, away), 0.45)
    c.lay("#38271a", c.on("Head") * skin * step(0.0135, 0.0100, away), 0.9)  # the rim of the lids
    c.eyes("#1a100a")


SPEC = {
    "from": "bird",  # as a bird, it is drawn with few triangles and is its own game mesh
    "height": 1.885, "profile": "hoofed-quadruped", "mass": 430, "heft": 0.62, "walk": "Amble", "trot": "Pace", "lies": "ruminant", "attacks": (), "call": (14, 18, 1.8), "tremble": 4, "swish": 9,
    "stride": 0.98, "carriage": {"neck": 0, "head": 0, "gait": 0.7}, "graze": {"head": 34, "stagger": 0.18}, "fur": (0.034, 0.085, 161), "relief": 0.0046, "lean": 0.8, "anatomy": 0.9, "face": 0.9, "cloven": True,
    "coat": coat, "gaze": 34,
}

M = None


class Shape:
    """Where the skin is, for the tack: points on the drawn rings, ``angle`` degrees from the back down the left side."""

    @staticmethod
    def between(rings, t, angle, lift):
        """On the surface at ``t`` rings from the first, straight between its neighbours."""
        t = min(max(t, 0.0), len(rings) - 1.0)
        i = min(int(t), len(rings) - 2)
        k = min(max(angle, 0.0), 180.0) / 180 * HALF
        j = min(int(k), HALF - 1)
        a, b = rings[i], rings[i + 1]
        on = lambda ring: ring[j].lerp(ring[j + 1], k - j)
        point = on(a).lerp(on(b), t - i)
        ahead = sum(b, Vector()) / len(b) - sum(a, Vector()) / len(a)
        beside = a[j + 1].lerp(b[j + 1], t - i) - a[j].lerp(b[j], t - i)
        out = ahead.cross(beside).normalized()
        middle = (sum(a, Vector()) / len(a)).lerp(sum(b, Vector()) / len(b), t - i)
        middle.y = 0
        out = out if out.dot(point - middle) > 0 else -out
        if angle <= 0.0 or angle >= 180.0:
            out.y = 0
            out.normalize()
        return point + out * lift

    def __init__(self):
        self.along = [row[0] for row in TRUNK]
        self.trunk_rings = [half_ring(x, z, 0, up, down, wide, narrow) for x, z, up, down, wide, narrow in TRUNK]
        self.neck_rings = [half_ring(x, z, lean, up, down, wide) for x, z, lean, up, down, wide in NECK]
        self.head_rings = [half_ring(x, z, lean, up, down, wide) for x, z, lean, up, down, wide in HEAD]

    def trunk(self, x, angle, lift):
        """At ``x`` metres along the trunk."""
        i = min(max(int(np.searchsorted(self.along, x)) - 1, 0), len(self.along) - 2)
        t = i + (x - self.along[i]) / (self.along[i + 1] - self.along[i])
        return self.between(self.trunk_rings, t, angle, lift)

    def neck(self, share, angle, lift):
        return self.between(self.neck_rings, share * (len(self.neck_rings) - 1), angle, lift)

    def head(self, share, angle, lift):
        return self.between(self.head_rings, share * (len(self.head_rings) - 1), angle, lift)


def build(texture_size=1024, samples=8, only=CLIPS):
    """The mount with its clips in the current scene; returns what the catalogue needs to know."""
    rig, bake = M.rig, M.bake
    scene = bpy.context.scene
    scene.render.fps, scene.render.fps_base = rig.RATE, 1.0
    obj = body()
    places = places_of()
    weigh(obj, places)
    M.bodies.tidy(obj)
    eye = eye_place()
    is_eye = lambda polygon: all((Vector((co.x, abs(co.y), co.z)) - eye).length < EYE * 1.02 for co in (obj.data.vertices[v].co for v in polygon.vertices))
    obj.data.attributes.new("region", "INT", "FACE").data.foreach_set("value", [int(is_eye(polygon)) for polygon in obj.data.polygons])
    for polygon in obj.data.polygons:
        polygon.use_smooth = True
    pieces = M.tack.build(obj)
    armature = rig.build_rig("MountArmature", SPEC["profile"], places, scene.collection)
    if texture_size:
        obj = M.species.wear("dromedary", SPEC, obj, armature, places, ["Main", "Eye"], texture_size, samples)
        tack = M.tack.wear(pieces, texture_size, samples)
    else:
        tack = bake.join(pieces, "tack")
    if "region" in obj.data.attributes:
        obj.data.attributes.remove(obj.data.attributes["region"])
    for mesh, name in ((obj, "dromedary"), (tack, "tack")):
        mesh.name = mesh.data.name = name
        mesh.modifiers.new("Armature", "ARMATURE").object = armature
        mesh.parent = armature
    controls = rig.add_controls(armature, SPEC["profile"])
    performer = rig.Performer(armature, SPEC["profile"], controls, obj)
    facts = {}
    for clip, poses, found in M.clips.perform(SPEC, performer, only):
        played = performer.play(poses, found["loop"])
        rig.write_action(armature, clip, played, found.get("joints"))
        found.update(sunk=round(float(played["sunk"]), 4), short=round(float(played["short"]), 4))
        facts[clip] = found
    rig.drop_controls(armature, controls)
    if facts:  # the exporter looks for actions only on an object that plays one
        first = bpy.data.actions[next(iter(facts))]
        armature.animation_data_create().action = first
        armature.animation_data.action_slot = first.slots[0]
    root = bpy.data.objects.new("levant-mounts.dromedary", None)
    scene.collection.objects.link(root)
    armature.parent = root
    root.rotation_euler = (0, 0, math.radians(-90))
    bpy.context.view_layer.update()
    gltf = lambda p: [round(p.y, 4), round(p.z, 4), round(p.x, 4)]  # +X forward here, +Z in the file; +Y left, +X there
    triangles = lambda mesh: sum(len(p.vertices) - 2 for p in mesh.data.polygons)
    joints = rig.PROFILES[SPEC["profile"]]["joints"]
    pommel = SHAPE.trunk(0.505, 0, 0.0)
    return {
        "animal": "dromedary", "profile": SPEC["profile"], "height": SPEC["height"], "massKg": SPEC["mass"], "hipHeight": round(performer.size, 4), "clips": facts,
        "joints": [joint for joint, _ in joints], "parents": dict(joints), "feet": {leg: gltf(performer.tail[f"Paw{leg}"]) for leg in performer.legs},
        "bends": {leg: rig.PROFILES[SPEC["profile"]]["bend"][leg[0]] for leg in performer.legs}, "triangles": triangles(obj), "tackTriangles": triangles(tack),
        "sockets": {"muzzle": gltf(places["Head"][1]), "back": gltf(places["Spine"][0]), "seat": gltf(SEAT), "rein": gltf(pommel + Vector((0.02, 0, 0.125))),
                    "stirrupLeft": gltf(Vector((0.430, 0.352, 0.831))), "stirrupRight": gltf(Vector((0.430, -0.352, 0.831)))},
        # The joint each socket rides on.
        "socketJoints": {"muzzle": "Head", "back": "Spine", "seat": "Chest", "rein": "Chest", "stirrupLeft": "Chest", "stirrupRight": "Chest"},
    }


SHAPE = Shape()


def bind(modules, gaits):
    """``modules``: name -> namespace, as the runner or a prototype loads them."""
    global M
    M = SimpleNamespace(**modules)
    M.behaviours.bind(M.rig, M.clips)
    M.clips.bind(M.rig, gaits, M.behaviours)
    M.bodies.bind(M.rig, M.bake)
    M.birds.bind(M.rig, M.bake, M.bodies)
    M.skins.bind(M.rig, M.bake, M.bodies)
    M.species.bind(M.rig, M.bake, M.bodies, M.clips, M.birds, M.skins)
    M.tack.bind(M.bake, M.bodies, SHAPE)


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    modules = {name: SimpleNamespace(**inputs.load_source(name)) for name in MODULES}
    with open(inputs["gaits"], encoding="utf8") as file:
        bind(modules, json.load(file))
    made = build(arguments["textureSize"], arguments["bakeSamples"])
    M.species.export(output_path)
    return {"recipe": "levant-dromedary-v1", "sampleRate": M.rig.RATE, **made}
