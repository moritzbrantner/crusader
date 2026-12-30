"""The Levant mounts' tack (kits/levant-mounts.md): an archer's saddle before the hump on a woven blanket, girths, breast strap and
crupper, saddle bags behind the hump, a halter and the rein.

``levant_dromedary.py`` declares this file as the Python input ``tack``, calls ``bind(bake, bodies, shape)`` and then ``build(body)``.
``shape`` says where the animal's skin is: ``trunk(x, angle, lift)``, ``neck(at, angle, lift)`` and ``head(at, angle, lift)`` give points on
it, the angle in degrees from the back down the left side. So the tack follows the animal when its proportions change.

Everything is one skinned mesh and one material. A piece carries where on it each vertex lies in metres (``across``, ``along``), and is
painted by that: stripes, lozenges, stitching, brass. Cloth and leather are baked apart, since their fine grain differs.
"""
import math

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

BAKE = BODIES = SHAPE = None
CLOTH, FRINGE, BAG, LEATHER, PAD, WOOD, BRASS, CORD = range(8)
SOFT = (CLOTH, FRINGE, BAG, CORD)


def bind(bake, bodies, shape):
    global BAKE, BODIES, SHAPE
    BAKE, BODIES, SHAPE = bake, bodies, shape


class Gear:
    """The pieces while they are laid: points, faces, and for each point its kind and its place on the piece."""

    def __init__(self):
        self.co, self.faces, self.kind, self.place, self.follow = [], [], [], [], []

    def add(self, points, kind, places, follow=None):
        base = len(self.co)
        self.co += [Vector(p) for p in points]
        self.kind += [kind] * len(points)
        self.place += [tuple(p) for p in places]
        self.follow += [follow(p) if callable(follow) else follow for p in points]
        return list(range(base, len(self.co)))

    def sheet(self, rows, kind, places, closed=False, follow=None, flip=False):
        """Quads between rows of equally many points. A closed one looks outward by itself."""
        laid = [self.add(row, kind, place, follow) for row, place in zip(rows, places)]
        count = len(rows[0])
        if closed:
            middle = lambda row: sum((Vector(p) for p in row), Vector()) / count
            wide = max(range(len(rows) - 1), key=lambda r: (Vector(rows[r][0]) - middle(rows[r])).length)
            a, b = [Vector(p) for p in rows[wide]], [Vector(p) for p in rows[wide + 1]]
            flip = sum((a[(i + 1) % count] - a[i]).cross(b[i] - a[i]).dot(a[i] - middle(rows[wide])) for i in range(count)) < 0
        for a, b in zip(laid, laid[1:]):
            for i in range(count if closed else count - 1):
                j = (i + 1) % count
                face = (a[i], a[j], b[j], b[i])
                self.faces.append(face[::-1] if flip else face)
        return laid

    def strip(self, points, outward, wide, kind, thick=0.005, follow=None):
        """A strap through ``points``, ``outward`` the skin's normal at each: a flat band with a rounded face."""
        rows, places, run = [], [], 0.0
        for i, (p, n) in enumerate(zip(points, outward)):
            a, b = points[max(i - 1, 0)], points[min(i + 1, len(points) - 1)]
            along = (b - a).normalized()
            side = along.cross(n).normalized()
            up = side.cross(along).normalized()
            run += (p - points[i - 1]).length if i else 0.0
            rows.append([p + side * wide * s + up * h * thick for s, h in ((-0.5, -0.6), (-0.42, 1.0), (0.42, 1.0), (0.5, -0.6))])
            places.append([(s * wide, run) for s in (-0.5, -0.42, 0.42, 0.5)])
        self.sheet(rows, kind, places, follow=follow, flip=True)

    def tube(self, points, radius, kind, count=5, follow=None):
        rows, places, run = [], [], 0.0
        for i, p in enumerate(points):
            a, b = points[max(i - 1, 0)], points[min(i + 1, len(points) - 1)]
            along = (b - a).normalized()
            side = along.cross(Vector((0, 0, 1)) if abs(along.z) < 0.9 else Vector((1, 0, 0))).normalized()
            up = side.cross(along)
            run += (p - points[i - 1]).length if i else 0.0
            r = radius[i] if isinstance(radius, (list, tuple)) else radius
            rows.append([p + (side * math.cos(2 * math.pi * k / count) + up * math.sin(2 * math.pi * k / count)) * r for k in range(count)])
            places.append([(r * k, run) for k in range(count)])
        self.sheet(rows, kind, places, True, follow)

    def tassel(self, at, long, wide, follow=None):
        """A bound head and a skirt of wool, hanging."""
        at = Vector(at)
        rows = [[at + Vector((r * math.cos(2 * math.pi * k / 5), r * math.sin(2 * math.pi * k / 5), -long * t)) for k in range(5)] for t, r in ((0.0, 0.15 * wide), (0.16, 0.62 * wide), (0.3, 0.36 * wide), (0.98, wide))]
        self.sheet(rows, FRINGE, [[(0.01 * k, long * t) for k in range(5)] for t in (0.0, 0.16, 0.3, 0.98)], True, follow)

    def ball(self, at, radius, kind, count=6, flat=1.0):
        at = Vector(at)
        rows = [[at + Vector((radius * s * math.cos(2 * math.pi * k / count), radius * s * math.sin(2 * math.pi * k / count), radius * c * flat)) for k in range(count)] for s, c in ((0.05, 1.0), (0.75, 0.66), (1.0, 0.0), (0.75, -0.66), (0.05, -1.0))]
        self.sheet(rows, kind, [[(0.01 * k, 0.01 * i) for k in range(count)] for i in range(5)], True)


def drape(gear, x0, x1, hem, kind, columns, rows, lift, slit=None, folds=0.006, seed=0.0):
    """Cloth over the back from flank to flank: it lies on the skin to where the body turns under, and hangs from there."""
    half = []
    for i in range(rows + 1):
        t = i / rows
        line, place = [], []
        for j in range(columns + 1):
            x = x0 + (x1 - x0) * j / columns
            turn = 88.0
            on, off = SHAPE.trunk(x, turn, lift), 0.62
            if t <= off:
                p = SHAPE.trunk(x, turn * t / off, lift)
                down = (t / off) * 0.45
            else:
                s = (t - off) / (1 - off)
                p = Vector((x, on.y + 0.012 * s + folds * s * math.sin(x * 46 + seed), on.z + (hem - on.z) * s))
                down = 0.45 + (on.z - hem) * s
            line.append(p)
            place.append((x - x0, down))
        half.append((line, place))
    for hand in (1, -1):
        gear.sheet([[Vector((p.x, p.y * hand, p.z)) for p in line] for line, _ in half], kind, [place for _, place in half], flip=hand > 0)
    ends = half[-1][0]
    return ends


def around(at_angle, start, stop, steps):
    points = [at_angle(start + (stop - start) * i / steps) for i in range(steps + 1)]
    return points


def outward_of(points, centre):
    return [(p - centre(p)).normalized() for p in points]


def build(body):
    """The tack over ``body`` (the bare game mesh with its weights, before it is baked), as two skinned meshes: soft and hard."""
    g = Gear()
    trunk, neck, head = SHAPE.trunk, SHAPE.neck, SHAPE.head
    axis = lambda p: Vector((p.x, 0, 1.14))
    both = (1, -1)
    mirror = lambda points, hand: [Vector((p.x, p.y * hand, p.z)) for p in points]

    # the blanket under the saddle, with tassels along its hem
    ends = drape(g, 0.045, 0.545, 0.965, CLOTH, 8, 9, 0.014, seed=0.6)
    for hand in both:
        for p in ends[::1]:
            g.tassel((p.x, (p.y + 0.002) * hand, p.z + 0.008), 0.085, 0.015)
    # the saddle: a stuffed leather pad, hollow in the middle, between a pommel and a higher cantle
    rows, places = [], []
    stations = 9
    for i in range(stations + 1):
        t = i / stations
        x = 0.110 + 0.385 * t
        rise = 0.030 + 0.060 * (1 - min(t / 0.28, 1)) ** 1.6 + 0.045 * max((t - 0.72) / 0.28, 0) ** 1.4
        edge = 1 - 0.55 * (abs(2 * t - 1) ** 5)
        spread = 60 * (1 - 0.18 * abs(2 * t - 1) ** 2)
        line, place = [], []
        for k in range(13):
            a = (k / 6 - 1) * spread
            plump = max(0.0, 1 - abs(k / 6 - 1) ** 4)
            p = trunk(x, abs(a), 0.016 + rise * edge * plump)
            line.append(Vector((p.x, p.y * (1 if a > 0 else -1), p.z)))
            place.append((a / 60 * 0.26, x))
        rows.append(line)
        places.append(place)
    g.sheet(rows, PAD, places)
    for row, inward in ((0, 0.012), (-1, -0.012)):  # close the pad's ends down onto the blanket
        g.sheet([rows[row], [Vector((p.x - inward, p.y, trunk(p.x, abs(a), 0.012).z)) for p, a in zip(rows[row], [(k / 6 - 1) * spread for k in range(13)])]], PAD, [places[row], [(u, v + 0.05) for u, v in places[row]]], flip=row == 0)
    # flaps down the sides, under the rider's legs
    for hand in both:
        flap = []
        for i in range(5):
            s = i / 4
            flap.append([trunk(0.175 + 0.255 * j / 4 + 0.02 * s, 52 + 44 * s, 0.026 - 0.006 * s) for j in range(5)])
        flap = [mirror(line, hand) for line in flap]
        g.sheet(flap, LEATHER, [[(0.255 * j / 4, 0.27 * i / 4) for j in range(5)] for i in range(5)], flip=hand > 0)
        # the stirrup leather and a wooden stirrup
        top, foot = Vector((0.340, 0.298, 1.16)), Vector((0.430, 0.352, 0.935))
        strap = [top.lerp(foot, k / 4) for k in range(5)]
        g.strip(mirror(strap, hand), [Vector((0, hand, 0))] * 5, 0.026, LEATHER, 0.004)
        ring = [foot + Vector((0.062 * math.sin(a), 0, -0.052 + 0.056 * math.cos(a))) for a in (2 * math.pi * k / 9 for k in range(10))]
        g.tube(mirror(ring, hand), 0.009, WOOD, 4)
    # pommel and cantle: carved boards over the pad's ends
    for x, height, wide, lean in ((0.505, 0.135, 0.105, 0.030), (0.105, 0.190, 0.165, -0.050)):
        base = trunk(x, 0, 0.0).z
        outline = [(-1.0, 0.0), (-0.92, 0.38), (-0.62, 0.76), (-0.22, 0.97), (0.0, 1.0), (0.22, 0.97), (0.62, 0.76), (0.92, 0.38), (1.0, 0.0)]
        front, back = ([Vector((x + lean * v + d, wide * u, base - 0.03 * u * u + (height + 0.02) * v)) for u, v in outline] for d in (0.013, -0.013))
        lower = [[Vector((x + d, wide * u, base - 0.055)) for u, _ in outline] for d in (0.013, -0.013)]
        flat = lambda line: [(p.y, p.z) for p in line]
        g.sheet([lower[0], front, back, lower[1]], WOOD, [flat(lower[0]), flat(front), flat(back), flat(lower[1])])
        g.ball((x + lean * 1.06, 0, base + height + 0.034), 0.024, BRASS)
        for u in (-0.6, 0.6):
            g.ball((x + lean * 0.6 + (0.014 if lean > 0 else -0.014), wide * u, base + height * 0.52), 0.010, BRASS, 5)
    # girths, breast strap and crupper
    for x, wide in ((0.205, 0.052), (0.395, 0.046)):
        ring = around(lambda a: trunk(x, a, 0.008), 84, 180, 8)
        for hand in both:
            g.strip(mirror(ring, hand), [(p - axis(p)).normalized() for p in mirror(ring, hand)], wide, CORD, 0.004)
    front = [trunk(0.485, 74, 0.020), trunk(0.545, 88, 0.014), neck(0.0, 112, 0.014), neck(0.10, 146, 0.014), neck(0.16, 180, 0.014)]
    behind = [trunk(-0.60, 62, 0.012), trunk(-0.72, 60, 0.012), trunk(-0.82, 62, 0.014), trunk(-0.872, 58, 0.020), Vector((-0.905, 0.030, 1.232)), Vector((-0.918, 0.0, 1.205))]
    for hand in both:
        for line, wide in ((front, 0.040), (behind, 0.026)):
            line = mirror(line, hand)
            g.strip(line, [Vector((0.25 if p.x > 0.5 else 0, p.y, 0.35 * (p.z - 1.0) - 0.05)).normalized() for p in line], wide, CORD, 0.004)
    g.tassel(neck(0.16, 180, 0.020) + Vector((0.01, 0, 0)), 0.13, 0.030)
    for hand in both:
        p = neck(0.04, 126, 0.018)
        g.tassel((p.x, p.y * hand, p.z), 0.09, 0.020)
    # the bags behind the hump, on a band across the back
    drape(g, -0.600, -0.420, 1.17, CLOTH, 4, 8, 0.012, folds=0.0)
    for hand in both:
        rows, places = [], []
        for z, long, out in ((1.225, 0.105, 0.018), (1.200, 0.142, 0.050), (1.110, 0.152, 0.082), (0.985, 0.158, 0.098), (0.895, 0.150, 0.088), (0.862, 0.128, 0.050)):
            x = -0.505
            skin = max(trunk(x + d, 90 if z > 1.1 else 104, 0.012).y for d in (-0.1, 0, 0.1))
            ring = [(1.0, 0.0), (0.86, 0.72), (0.32, 1.0), (-0.32, 1.0), (-0.86, 0.72), (-1.0, 0.0), (-0.5, -0.02), (0.5, -0.02)]
            rows.append([Vector((x + long * u, (skin + out * v) * hand, z)) for u, v in ring])
            places.append([(long * u, 1.23 - z) for u, _ in ring])
        g.sheet(rows, BAG, places, True)
        bottom = rows[-1]
        hub = sum(bottom, Vector()) / 8
        g.sheet([bottom, [hub] * 8], BAG, [places[-1], [(0, 0.38)] * 8], True)
        for u in (-0.115, -0.04, 0.04, 0.115):
            g.tassel((-0.505 + u, rows[-2][2].y - 0.012 * hand, 0.878), 0.10, 0.017)
        # the flap, buckled down
        lid = [[Vector((-0.505 + 0.146 * u, rows[k][2].y + (0.010 + 0.004 * k) * hand - 0.03 * abs(u) ** 3 * hand, z)) for u in (-1, -0.5, 0, 0.5, 1)] for k, z in ((0, 1.232), (1, 1.200), (2, 1.120), (2, 1.055))]
        g.sheet(lid, LEATHER, [[(0.146 * u, 0.06 * k) for u in (-1, -0.5, 0, 0.5, 1)] for k in range(4)], flip=hand > 0)
        g.ball((-0.505, lid[-1][2].y + 0.004 * hand, 1.068), 0.012, BRASS, 5)
    # the halter: noseband, brow and throat strap, cheeks, and a rein to the pommel
    middle = lambda at: (head(at, 0, 0.0) + head(at, 180, 0.0)) / 2
    for at, wide in ((0.575, 0.022), (0.115, 0.022)):
        ring = around(lambda a: head(at, a, 0.007), 0, 180, 7)
        for hand in both:
            line = mirror(ring, hand)
            g.strip(line, [(p - middle(at)).normalized() for p in line], wide, CORD, 0.0035)
    for hand in both:
        line = mirror([head(0.115 + 0.46 * k / 5, 116 - 4 * k, 0.007) for k in range(6)], hand)  # under the eye
        g.strip(line, [Vector((0, hand, -0.35)).normalized()] * 6, 0.020, CORD, 0.0035)
        ring = head(0.575, 96, 0.012)
        g.ball((ring.x, ring.y * hand, ring.z), 0.013, BRASS, 6)
        for a in (20, 48):
            p = head(0.115, a, 0.010)
            g.tassel((p.x + 0.012, p.y * hand, p.z), 0.052, 0.011)
        # the rein sags beside the neck and is hitched to the pommel
        a, b = Vector((ring.x, ring.y, ring.z)), Vector((0.525, 0.030, trunk(0.505, 0, 0).z + 0.125))
        line = []
        for k in range(13):
            t = k / 12
            p = a.lerp(b, t)
            p.z -= 0.20 * 4 * t * (1 - t) * (1 - 0.35 * t)
            p.y += 0.075 * math.sin(math.pi * t) ** 0.8
            line.append(p)
        length = [k / 12 for k in range(13)]
        g.tube(mirror(line, hand), 0.0065, CORD, 4, follow=lambda p, line=mirror(line, hand): min(range(13), key=lambda k: (line[k] - p).length) / 12)
    return finished(g, body)


def finished(g, body):
    """Two meshes, soft and hard, that move with the skin under them."""
    names, held = BODIES.weights_of(body)
    co = [Vector(p) for p in BODIES.coords(body)]
    faces = [tuple(p.vertices) for p in body.data.polygons]
    tree = BVHTree.FromPolygons(co, faces)
    column = {name: i for i, name in enumerate(names)}
    limbs = [i for name, i in column.items() if name[-2:] in ("FL", "FR", "HL", "HR")]
    weights = np.zeros((len(g.co), len(names)))
    for i, p in enumerate(g.co):
        t = g.follow[i]
        if t is not None:  # the rein: from the head along the neck to the saddle
            chain = ("Head", "Neck3", "Neck2", "Neck", "Chest")
            at = max(0.0, min(3.999, (t - 0.06) / 0.88 * 4))
            k = int(at)
            weights[i, column[chain[k]]] += 1 - (at - k)
            weights[i, column[chain[k + 1]]] += at - k
            continue
        hit, _, face, _ = tree.find_nearest(p)
        near = np.array([1 / max((hit - co[v]).length, 1e-5) for v in faces[face]])
        weights[i] = (held[list(faces[face])] * (near / near.sum())[:, None]).sum(0)
        weights[i, limbs] *= 0.12  # leather lies on the shoulder, it does not walk with the leg
        if weights[i].sum() < 0.05:
            weights[i, column["Chest" if p.x > 0 else "Body"]] = 1.0
    weights /= weights.sum(1, keepdims=True)
    # neighbours on a piece move alike
    links = [set() for _ in g.co]
    for face in g.faces:
        for v in face:
            links[v].update(face)
    for _ in range(3):
        weights = np.stack([weights[list(near)].mean(0) if near else weights[i] for i, near in enumerate(links)])
    out = []
    for name, wanted in (("soft", True), ("hard", False)):
        used, made = {}, []
        for face in g.faces:
            if (g.kind[face[0]] in SOFT) == wanted:
                made.append(tuple(used.setdefault(v, len(used)) for v in dict.fromkeys(face)))
        made = [face for face in made if len(face) > 2]
        mesh = bpy.data.meshes.new(f"tack.{name}")
        mesh.from_pydata([tuple(g.co[v]) for v in used], [], made)
        obj = bpy.data.objects.new(f"tack.{name}", mesh)
        bpy.context.scene.collection.objects.link(obj)
        order = list(used)
        mesh.attributes.new("kind", "FLOAT", "POINT").data.foreach_set("value", [float(g.kind[v]) for v in order])
        for k, key in enumerate(("across", "along")):
            mesh.attributes.new(key, "FLOAT", "POINT").data.foreach_set("value", [g.place[v][k] for v in order])
        BODIES.set_weights(obj, names, weights[order])
        BAKE.triangulate(obj)
        for polygon in mesh.polygons:
            polygon.use_smooth = True
        out.append(obj)
    return out


# ---------------------------------------------------------------- painting

def tri(x):
    """A triangle wave between 0 and 1."""
    return np.abs(((x + 0.5) % 1.0) - 0.5) * 2


def paint(high):
    """Dyed wool, leather, wood and brass, by kind and by where on its piece a vertex lies."""
    read = lambda key: np.array([d.value for d in high.data.attributes[key].data])
    kind, u, v = np.round(read("kind")).astype(int), read("across"), read("along")
    co = BAKE.coords(high)
    n = len(co)
    colour, rough, metal, relief = np.zeros((n, 3)), np.full(n, 0.9), np.zeros(n), np.zeros(n)
    madder, indigo, cream, black, ochre = (np.array(BAKE.srgb(c)) for c in ("#7d2a1e", "#27364f", "#d8c7a3", "#2a211d", "#b27a34"))

    def woven(at, down, border):
        """Bands across the hang with rows of lozenges in them, as Bedouin weavers lay them."""
        band = np.floor(down / 0.055).astype(int)
        inside = (down / 0.055) % 1.0
        base = np.where((band % 4 == 0)[:, None], madder, np.where((band % 4 == 1)[:, None], black, np.where((band % 4 == 2)[:, None], madder * 0.92, indigo)))
        lozenge = (tri(at / 0.05) + tri(inside + 0.5)) < 0.62
        base = np.where((lozenge & (band % 2 == 0))[:, None], cream, base)
        chain = (np.abs(inside - 0.5) < 0.16) & (tri(at / 0.022) < 0.5)
        base = np.where((chain & (band % 2 == 1))[:, None], ochre, base)
        line = np.abs(inside - 0.02) < 0.035
        base = np.where(line[:, None], cream * 0.9, base)
        return np.where(border[:, None], black, base)
    cloth = np.isin(kind, (CLOTH, BAG))
    edge = (u < 0.014) & (kind == CLOTH)
    colour = np.where(cloth[:, None], woven(u, v, edge), colour)
    relief += cloth * 0.0012 * np.sin(v * 2 * math.pi / 0.0046)
    fringe = kind == FRINGE
    strands = 0.75 + 0.35 * tri(np.arctan2(co[:, 1], co[:, 0]) * 9 + co[:, 0] * 160)
    colour = np.where(fringe[:, None], np.where((v < 0.03)[:, None], ochre, np.where((np.floor(co[:, 0] * 14) % 2 == 0)[:, None], madder, black * 1.3)) * strands[:, None], colour)
    cord = kind == CORD
    twist = tri((u + v) / 0.016)
    colour = np.where(cord[:, None], np.where((twist < 0.5)[:, None], np.array(BAKE.srgb("#5b3a22")), np.array(BAKE.srgb("#8b2f22"))), colour)
    relief += cord * 0.0015 * twist
    leather = np.isin(kind, (LEATHER, PAD))
    worn = BAKE.fractal(co, 14, 4, 3)
    hide = np.array(BAKE.srgb("#6a3a22")) * (1 + 0.5 * worn)[:, None]
    seat = (kind == PAD) & (np.abs(u) < 0.11)
    hide = np.where(seat[:, None], np.array(BAKE.srgb("#7c4627")) * (1 + 0.45 * worn)[:, None], hide)
    seam = (kind == PAD) & (np.abs(np.abs(u) - 0.115) < 0.0045)
    hide = np.where((seam & (tri(v / 0.012) < 0.6))[:, None], cream * 0.8, hide)
    colour = np.where(leather[:, None], hide, colour)
    relief -= 0.004 * seam
    rough = np.where(leather, 0.62 - 0.12 * worn, rough)
    wood = kind == WOOD
    grain = BAKE.fractal(co * np.array((1.0, 5.0, 1.0)), 9, 4, 5)
    colour = np.where(wood[:, None], np.array(BAKE.srgb("#5c4027")) * (1 + 0.9 * grain)[:, None], colour)
    rough = np.where(wood, 0.6, rough)
    brass = kind == BRASS
    colour = np.where(brass[:, None], np.array(BAKE.srgb("#b8923f")), colour)
    rough, metal = np.where(brass, 0.34, rough), np.where(brass, 1.0, metal)
    dust = np.clip((1.15 - co[:, 2]) / 0.5, 0, 1) * 0.28 * (0.6 + worn) * ~brass
    colour = colour * (1 - dust)[:, None] + np.array(BAKE.srgb("#a5865a")) * dust[:, None]
    BAKE.displace(high, relief)
    BAKE.paint(high, np.clip(colour, 0.003, 1), np.clip(rough, 0.2, 1), metal=metal)


def wear(pieces, size, samples):
    """Bake the painted copies onto one atlas and join the pieces; returns the tack."""
    BAKE.unwrap(pieces, 0.004)
    parts = []
    for low, grain in zip(pieces, ("cloth", "leather")):
        high = BAKE.duplicate(low, f"{low.name}.high")
        count = sum(len(p.vertices) - 2 for p in low.data.polygons)
        levels = max(2, min(5, round(math.log(260000 / count, 4))))
        BAKE.apply_modifier(high, "SUBSURF", levels=levels, render_levels=levels, subdivision_type="SIMPLE")
        paint(high)
        high.data.materials.clear()
        high.data.materials.append(BAKE.high_material(f"{low.name}_bake", grain))
        part = BAKE.Part(low.name, high, low, grain)
        part.sculpted = True
        parts.append(part)
    material = BAKE.bake(parts, "levant-mounts-tack", size, samples, 0.012)
    material.use_backface_culling = False
    for part in parts:
        bpy.data.objects.remove(part.high, do_unlink=True)
    tack = BAKE.join(pieces, "tack")
    for name in ("kind", "across", "along"):
        if name in tack.data.attributes:
            tack.data.attributes.remove(tack.data.attributes[name])
    BAKE.limit_weights(tack)
    return tack
