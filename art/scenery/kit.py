"""The scenery kit: camp and siege goods, building details, trees, scrub and boulders.

usage: blender -b --factory-startup --python kit.py [-- only,these,pieces]

Writes ~/.cache/crusader-art/kit.raw.glb (pack.sh makes assets/scenery/kit.glb of it), one node per piece and level of detail (NAME.0 is nearest).
"""

import math
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

import bpy
import numpy as np
from mathutils import Euler, Matrix, Vector

import meshlib
from meshlib import DYE, LAYER, TAU, Glb, Piece, bake, fbm

HERE = Path(__file__).parent
CACHE = Path(
    os.environ.get("CRUSADER_ART_CACHE", Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "crusader-art")
)
RAW = Path(os.environ.get("CRUSADER_KIT_RAW", CACHE / "kit.raw.glb"))
ONLY = set(sys.argv[sys.argv.index("--") + 1].split(",")) if "--" in sys.argv else None
PIECES = {}


def piece(levels=1, **opts):
    def wrap(fn):
        PIECES[fn.__name__] = (fn, levels, opts)
        return fn
    return wrap


WOOD = (1.0, 0.94, 0.86)
DARK = (0.62, 0.52, 0.42)
PALE = (1.16, 1.1, 1.0)
LINEN = (1.12, 1.07, 0.98)
# The straw surface greyed to cordage.
HEMP = (0.62, 0.62, 0.62)
BRASS = (2.6, 1.95, 0.95)


def lathe_ball(p, at, r, layer="iron", tint=BRASS, sides=8):
    p.lathe([(0.002, -r), (r * 0.7, -r * 0.7), (r, 0), (r * 0.7, r * 0.7), (0.002, r)], sides, layer, tint, at)


# ---- tents ------------------------------------------------------------------------------
def pavilion(p, lod, a, b, eave, ridge, gores, door=0.72, dyed_walls=True):
    """An oblong pavilion round a rounded rectangle of half width a and half length a + b:
    a concave roof in gores from the ridge pole, a scalloped valance, gathered walls."""
    sub = [4, 2, 1][lod]
    rows, wall_rows = [8, 4, 2][lod], [4, 2, 1][lod]
    n = gores * sub
    half = TAU * a / 2
    per = TAU * a + 4 * b

    def rim(u):
        """Point and outward normal on the plan at u in 0..1, from the middle of the +z end."""
        s = (u % 1) * per
        q = half / 2
        if s < q:
            t = s / a
            return (a * math.sin(t), b + a * math.cos(t)), (math.sin(t), math.cos(t))
        s -= q
        if s < 2 * b:
            return (a, b - s), (1, 0)
        s -= 2 * b
        if s < half:
            t = s / a
            return (a * math.cos(t), -b - a * math.sin(t)), (math.cos(t), -math.sin(t))
        s -= half
        if s < 2 * b:
            return (-a, -b + s), (-1, 0)
        s -= 2 * b
        t = s / a
        return (-a * math.cos(t), b + a * math.sin(t)), (-math.cos(t), math.sin(t))

    def roof(u, v):
        (x, z), (nx, nz) = rim(u)
        x, z = x + nx * 0.09, z + nz * 0.09
        rz = max(-b, min(b, z))
        s = 1 - v  # 0 at the ridge
        g = u * gores % 1
        # Canvas hangs in from pole to eave, and between the seams of its gores.
        y = eave + (ridge - eave) * (1 - s) ** 1.42 - 0.05 * math.sin(math.pi * g) * 4 * s * (1 - s)
        if b:
            y -= 0.10 * (1 - (rz / b) ** 2) * (1 - s) ** 3
        y += 0.012 * fbm((x * 2, y * 2, z * 2))
        return (x * s, y, rz + (z - rz) * s)

    stripe = lambda i, j: (i // sub) % 2 == 1
    p.sheet(roof, n, rows, "canvas", LINEN, dye=stripe, flip=False)

    def valance(u, v):
        (x, z), (nx, nz) = rim(u)
        g = u * gores % 1
        drop = 0.2 + 0.13 * math.sqrt(max(0, 1 - (2 * g - 1) ** 2))
        flare = 0.1 + 0.03 * math.sin(u * gores * TAU * 0.5) * v
        return (x + nx * flare, eave + 0.01 - drop * v, z + nz * flare)

    p.sheet(valance, gores * max(2, sub), 1, "canvas", LINEN, dye=lambda i, j: (i // max(2, sub)) % 2 == 0, flip=True)

    folds = gores * 2.0
    openw = door / per

    def wall(u, v):
        (x, z), (nx, nz) = rim(u)
        wob = 0.05 * math.sin(u * folds * TAU) * (0.25 + 0.75 * v) + 0.03 * fbm((u * 40, v * 2, 1)) + 0.05 * v
        return (x + nx * wob, eave * (1 - v) - 0.06 * v, z + nz * wob)

    if lod < 2:
        gap = lambda i, j: min(abs((i + 0.5) / n), abs(1 - (i + 0.5) / n)) < openw
        p.sheet(wall, n, wall_rows, "canvas", (0.98, 0.93, 0.85), skip=gap, flip=True, dye=(lambda i, j: False))
        # The door's curtains, gathered back to either side.
        for s in (-1, 1):
            def curtain(u, v):
                gather = 0.32 + 0.68 * abs(v - 0.55) ** 0.8 * 1.3
                x = s * (door - 0.02 - 0.42 * u * gather)
                z = a + b + 0.05 + 0.05 * math.sin(u * 5 * TAU) - (x * x) / (2 * a)
                return (x, eave * (1 - v) + 0.02, z)
            p.sheet(curtain, 12 if lod == 0 else 5, 6 if lod == 0 else 3, "canvas", LINEN, flip=s > 0, dye=lambda i, j: True)
    else:
        p.sheet(wall, n, 1, "canvas", (0.98, 0.93, 0.85), flip=True)
    # Poles, finials, guys and pegs.
    for s in ((-1, 1) if b else (0,)):
        p.tube([(0, 0, s * b), (0, ridge + 0.34, s * b)], [0.055, 0.035], [8, 6, 4][lod], "timber", WOOD)
        if lod < 2:
            lathe_ball(p, (0, ridge + 0.4, s * b), 0.075, sides=[10, 6][lod])
    if lod < 2:
        guys = gores // 2
        for k in range(guys):
            u = (k + 0.5) / guys
            (x, z), (nx, nz) = rim(u)
            foot = (x + nx * 0.95, 0.0, z + nz * 0.95)
            p.rope((x + nx * 0.09, eave, z + nz * 0.09), (foot[0], 0.1, foot[2]), 0.03, 0.012, 3 if lod == 0 else 1, 4 if lod == 0 else 3)
            if lod == 0:
                p.beam((foot[0] + nx * 0.07, 0.17, foot[2] + nz * 0.07), (foot[0] - nx * 0.05, -0.12, foot[2] - nz * 0.05), 0.045, tint=DARK, bevel=0.01)
    if lod == 0:
        # What the open door shows: a rug, a cot and a chest in the shade.
        p.box((a * 1.0, 0.02, 2.0), (0, 0.02, b + a - 1.6), layer="canvas", tint=(0.55, 0.3, 0.22), dye=True)
        p.box((0.85, 0.12, 1.9), (-a * 0.5, 0.42, b), layer="canvas", tint=(0.85, 0.8, 0.7))
        for x in (-0.38, 0.38):
            for z in (-0.88, 0.88):
                p.box((0.06, 0.4, 0.06), (-a * 0.5 + x, 0.2, b + z), tint=DARK)
        p.box((0.9, 0.5, 0.5), (a * 0.42, 0.25, b * 0.2), layer="timber", tint=DARK)


@piece(3, reach=2.4)
def tent_big(p, lod):
    pavilion(p, lod, 3.16, 1.34, 2.02, 4.35, 24)


@piece(3, reach=2.2)
def tent_bell(p, lod):
    pavilion(p, lod, 2.5, 0.0, 1.85, 4.1, 18, door=0.62)


@piece(3, reach=2.0)
def tent_small(p, lod):
    """A ridge tent on two uprights and a ridge pole, 4 × 5.2 m, its front flaps tied open."""
    w, d, eave, ridge = 1.98, 2.55, 0.95, 2.5
    nz, nr, nw = [20, 10, 4][lod], [9, 4, 1][lod], [3, 1, 1][lod]
    stripes = 10

    def top(z):
        return ridge - 0.09 * (1 - (z / d) ** 2)

    def edge(z):
        # Between its guys the eave lifts a little.
        return eave + 0.05 * abs(math.sin(z / d * 2.5 * math.pi))

    for s in (-1, 1):
        def roof(u, v):
            z = -d - 0.12 + (2 * d + 0.24) * u
            t = v
            x = t * (w + 0.12)
            y = top(z) * (1 - t) + edge(z) * t
            y -= 0.10 * math.sin(math.pi * t) * (0.65 + 0.35 * math.cos(z * 2.6)) + 0.02 * fbm((x * 1.6, z * 2.2, s), 3)
            return (s * x, y, z)

        p.sheet(roof, nz, nr, "canvas", LINEN, dye=lambda i, j: int((i + 0.5) / nz * stripes) % 2 == 0, flip=s < 0)

        def side(u, v):
            z = -d + 2 * d * u
            wob = 0.045 * math.sin(u * 9 * TAU + s) * (0.3 + 0.7 * v)
            return (s * (w + wob), edge(z) * (1 - v) - 0.05 * v, z)

        p.sheet(side, nz * 2 if lod == 0 else nz, nw, "canvas", (0.96, 0.91, 0.83), flip=s < 0)
        if lod < 2:
            def valance(u, v):
                z = -d - 0.12 + (2 * d + 0.24) * u
                g = u * stripes % 1
                return (s * (w + 0.13), edge(z) - v * (0.1 + 0.1 * math.sqrt(max(0, 1 - (2 * g - 1) ** 2))), z)
            k = [4, 2][lod]
            p.sheet(valance, stripes * k, 1, "canvas", LINEN, dye=lambda i, j: (i // k) % 2 == 1, flip=s < 0)

    def gable(x):
        t = abs(x) / (w + 0.12)
        return ridge * (1 - t) + eave * t - 0.12 * math.sin(math.pi * t) - 0.02

    def back(u, v):
        x = -w + 2 * w * u
        return (x, gable(x) * (1 - v), -d + 0.04 * math.sin(u * 7 * TAU) * v)

    p.sheet(back, [22, 10, 4][lod], [4, 2, 1][lod], "canvas", (0.96, 0.91, 0.83), flip=False)
    for s in (-1, 1):
        def front(u, v):
            # Laced at the peak and drawn aside at the foot.
            open_ = 0.72 * v**0.7
            x = s * (open_ + (w - open_) * u)
            fold = 0.06 * math.sin(u * 4 * TAU) * v
            return (x, gable(x) * (1 - v) + 0.0, d + fold + 0.12 * (1 - u) * v)
        p.sheet(front, [12, 6, 2][lod], [6, 3, 2][lod], "canvas", LINEN, flip=s < 0, dye=(lambda i, j: False))
    for z in (-d + 0.02, d - 0.02):
        p.tube([(0, 0, z), (0, ridge + 0.32, z)], [0.05, 0.035], [8, 5, 4][lod], tint=WOOD)
    if lod < 2:
        p.tube([(0, ridge - 0.03, -d - 0.25), (0, ridge - 0.03, d + 0.25)], 0.04, [7, 5][lod], tint=WOOD)
        for z in np.linspace(-d, d, 5):
            for s in (-1, 1):
                p.rope((s * (w + 0.1), edge(z), z), (s * (w + 0.95), 0.08, z * 1.08), 0.02, 0.011, 3 if lod == 0 else 1, 4 if lod == 0 else 3)
                if lod == 0:
                    p.beam((s * (w + 1.0), 0.16, z * 1.08), (s * (w + 0.9), -0.1, z * 1.08), 0.045, tint=DARK, bevel=0.01)
        for s in (-1, 1):
            p.rope((0, ridge + 0.2, s * d), (0, 0.06, s * (d + 1.75)), 0.03, 0.012, 3)
    if lod == 0:
        p.box((1.6, 0.14, 2.0), (-0.75, 0.08, -0.5), layer="straw", tint=(0.9, 0.85, 0.8))
        p.box((1.3, 0.05, 1.7), (-0.75, 0.17, -0.5), layer="canvas", tint=(0.5, 0.36, 0.28), dye=True)
        p.box((0.5, 0.4, 0.8), (1.1, 0.2, -1.2), tint=DARK)


# ---- palisade ---------------------------------------------------------------------------
def log(p, lod, r, seed):
    """A sharpened stake 1 m tall above its foot; instances stretch it to length."""
    sides = [9, 6, 5][lod]
    rng = np.random.default_rng(seed)
    lean = rng.normal(0, 0.018, 2)
    ys = [-0.3, 0.0, 0.35, 0.7, 0.87, 1.0] if lod == 0 else [-0.3, 0.86, 1.0]
    path = [(lean[0] * math.sin(y * 3), y, lean[1] * math.sin(y * 4)) for y in ys]
    radii = [r * 1.05, r, r * 0.97, r * 0.95, r * 0.93, 0.008] if lod == 0 else [r * 1.04, r * 0.94, 0.008]
    # The point is hewn: paler wood.
    p.tube(path[:-1], radii[:-1], sides, "timber", (0.88, 0.8, 0.7), caps=False, rough=0.13 if lod == 0 else 0)
    p.tube(path[-2:], radii[-2:], 5, "timber", (1.25, 1.12, 0.92), caps=False)


for i, r in enumerate((0.125, 0.112)):
    def make(p, lod, r=r, i=i):
        log(p, lod, r, 100 + i)
    make.__name__ = f"log{i}"
    piece(3, reach=0.7, ground=False)(make)


@piece(2, reach=0.6, ground=False)
def rail(p, lod):
    """A lashed rail, 1 m along x (stretched to its panel)."""
    p.tube([(-0.53, 0.01, 0), (0, -0.012, 0.01), (0.53, 0.008, 0)], [0.06, 0.056, 0.052], [7, 4][lod], tint=(0.85, 0.76, 0.65), rough=0.12 if lod == 0 else 0)


@piece(1, reach=0.4, ground=False)
def lashing(p, lod):
    """Three turns of rope round a log and the rail behind it."""
    for k in range(3):
        t = (k - 1) * 0.027
        pts = [(math.cos(a) * 0.142, t + 0.035 * math.cos(a), math.sin(a) * 0.2 - 0.02) for a in np.linspace(0, TAU, 11)]
        p.tube(pts, 0.014, 4, "straw", HEMP, caps=False)


@piece(2, reach=0.8)
def stakes(p, lod):
    """A hedge of slanted stakes over a trunk, against horses. 3 m wide."""
    p.tube([(-1.5, 0.42, 0), (0, 0.4, 0.03), (1.5, 0.43, 0)], [0.12, 0.11, 0.1], [9, 5][lod], "bark", (1.5, 1.4, 1.2))
    for k in range(9 if lod == 0 else 6):
        x = -1.35 + k * 2.7 / (8 if lod == 0 else 5)
        s = 1 if k % 2 else -1
        a, b = Vector((x + p.u(-0.05, 0.05), -0.05, -s * 0.75)), Vector((x + p.u(-0.1, 0.1), p.u(1.05, 1.3), s * 0.8))
        c = a.lerp(b, 0.86)
        p.tube([a, c], [0.055, 0.05], [7, 4][lod], tint=(0.9, 0.82, 0.72), caps=False)
        p.tube([c, b], [0.05, 0.005], [5, 4][lod], tint=(1.25, 1.12, 0.92), caps=False)


# ---- goods ------------------------------------------------------------------------------
@piece(3)
def haystack(p, lod):
    """A rick of straw thatched round its pole, with loose wisps at the foot."""
    prof = [(1.02, 0.0), (1.12, 0.3), (1.14, 0.7), (1.02, 1.15), (0.78, 1.6), (0.46, 1.98), (0.16, 2.22), (0.03, 2.3)]
    n = [26, 14, 8][lod]
    if lod == 2:
        prof = prof[::2] + prof[-1:]

    def skin(u, v):
        k = v * (len(prof) - 1)
        i = min(len(prof) - 2, int(k))
        r = prof[i][0] + (prof[i + 1][0] - prof[i][0]) * (k - i)
        y = prof[i][1] + (prof[i + 1][1] - prof[i][1]) * (k - i)
        a = u * TAU
        w = fbm((math.cos(a) * 1.6, y * 1.3, math.sin(a) * 1.6), 3)
        r *= 1 + 0.3 * w
        return (r * math.sin(a), y + 0.05 * w - 0.03, r * math.cos(a))

    def tone(c):
        k = round(0.86 + 0.5 * fbm((c.x * 2.2, c.y * 3.1, c.z * 2.2), 3) - 0.2 * max(0, 0.5 - c.y), 2)
        return (k, k * 0.95, k * 0.84)

    p.sheet(skin, n, [20, 8, 4][lod], "straw", tone)
    p.tube([(0.02, 2.0, 0), (0.05, 2.62, 0.02)], 0.035, 5, tint=WOOD)
    # Straw combed down the sides breaks the outline.
    for k in range([96, 44, 14][lod]):
        a = k * 2.4
        v = 0.16 + 0.8 * ((k * 0.618) % 1)
        x, y, z = skin(a / TAU % 1, v)
        s = [0.62, 0.8, 1.25][lod] * p.u(0.75, 1.2)
        o = Vector((math.sin(a), 0, math.cos(a)))
        t = p.u(0.78, 1.1)
        foot = Vector((x, y + 0.12, z)) - o * 0.03
        p.card(foot, o * p.u(0.45, 0.95) + Vector((p.u(-0.3, 0.3), -0.9, p.u(-0.3, 0.3))), s, (0, 3), o, ((0, 0.2, 0), 1.1), 0.1, (t, t * 0.95, t * 0.86), 0.12, 1, aspect=1.2)
    for k in range([22, 8, 0][lod]):
        a, r = p.u(0, TAU), p.u(0.9, 1.25)
        p.card((r * math.sin(a), -0.03, r * math.cos(a)), (math.sin(a) * 1.1, 0.4, math.cos(a) * 1.1), p.u(0.4, 0.7), (0, 3), (math.sin(a), 0.4, math.cos(a)), tint=(0.98, 0.92, 0.82), sway=0.15, rows=1)


@piece(2)
def sheaves(p, lod):
    """Bundles of straw, bound and heaped."""
    for x, y, z, yaw, roll in ((-0.32, 0.2, 0, 0.1, 0), (0.3, 0.2, 0.05, -0.12, 1), (0.0, 0.52, 0.0, 0.3, 2), (0.15, 0.19, 0.62, 1.45, 3)):
        p.m = Matrix.Translation((x, y, z)) @ Matrix.Rotation(yaw, 4, "Y")
        L = 0.52
        p.tube([(0, 0, -L), (0, 0.01, -L * 0.5), (0, -0.01, -0.05), (0, 0, 0.05), (0, 0.01, L * 0.5), (0, 0, L)], [0.25, 0.215, 0.17, 0.17, 0.215, 0.26], [11, 6][lod], "straw", (1.1, 1.03, 0.94), rough=0.1)
        if lod == 0:
            p.tube([(math.cos(a) * 0.182, math.sin(a) * 0.182, 0) for a in np.linspace(0, TAU, 11)], 0.016, 4, "straw", HEMP, caps=False)
            for e in (-1, 1):
                p.card((0, -0.16, e * L * 0.9), (0, 0, e), 0.4, (0, 3), (0, 1, 0.1), rows=1, sway=0, tint=(1.05, 1, 0.9))
    p.m = Matrix.Identity(4)


@piece(2)
def crate(p, lod):
    s = 0.86
    if lod:
        p.box((s, 0.78, s), (0, 0.39, 0), layer="planks", tint=(1.1, 1.0, 0.9))
        return
    for ax in range(4):
        p.m = Matrix.Rotation(ax * math.pi / 2, 4, "Y")
        for k in range(4):
            y = 0.1 + k * 0.19
            p.box((s - 0.02, 0.182, 0.028), (p.u(-0.006, 0.006), y + 0.02, s / 2 - 0.02), Euler((0, 0, p.u(-0.008, 0.008))), tint=(p.u(0.8, 1.05), p.u(0.75, 0.95), 0.8), bevel=0.006)
        p.box((0.09, 0.8, 0.035), (s / 2 - 0.05, 0.4, s / 2 + 0.008), tint=DARK, bevel=0.008)
        p.box((0.09, 0.8, 0.035), (-s / 2 + 0.05, 0.4, s / 2 + 0.008), tint=DARK, bevel=0.008)
    p.m = Matrix.Identity(4)
    for k in range(4):
        p.box((s + 0.02, 0.03, 0.212), (0, 0.8 + p.u(0, 0.006), -0.33 + k * 0.22), Euler((0, p.u(-0.01, 0.01), 0)), tint=(p.u(0.85, 1.1), p.u(0.8, 1.0), 0.84), bevel=0.006)
    for x in (-0.3, 0.3):
        p.box((0.08, 0.025, s), (x, 0.825, 0), tint=DARK, bevel=0.006)


def barrel_at(p, lod, at=(0, 0, 0), r=0.34, h=0.92):
    prof = [(r * (0.82 + 0.18 * math.sin(math.pi * t)), h * t) for t in np.linspace(0, 1, [8, 4][lod])]
    sides = [20, 10][lod]
    verts, faces = [], []
    p.lathe(prof, sides, "timber", (0.95, 0.8, 0.64), at)
    rr = prof[-1][0]
    p.lathe([(rr, h), (rr - 0.03, h), (rr - 0.035, h - 0.035), (0.004, h - 0.03)], sides, "timber", (0.8, 0.66, 0.5), at)
    for t in (0.09, 0.27, 0.73, 0.91):
        rr = r * (0.82 + 0.18 * math.sin(math.pi * t)) + 0.006
        p.lathe([(rr, h * t - 0.024), (rr + 0.005, h * t - 0.02), (rr + 0.005, h * t + 0.02), (rr, h * t + 0.024)], sides, "iron", (1, 0.95, 0.9), at)


@piece(2)
def barrel(p, lod):
    barrel_at(p, lod)
    if lod == 0:
        p.m = Matrix.Translation((0.62, 0.27, 0.2)) @ Euler((0, 0.5, math.pi / 2)).to_matrix().to_4x4()
        barrel_at(p, lod, (0, -0.35, 0), 0.27, 0.72)
        p.m = Matrix.Identity(4)


def wheel(p, lod, at, r=0.62, spokes=10):
    x, y, z = at
    n = [20, 10][lod]
    ring = lambda q, off: [(x + off, y + q * math.sin(TAU * k / n), z + q * math.cos(TAU * k / n)) for k in range(n + 1)]
    verts, faces = [], []
    for k in range(n + 1):
        a = TAU * k / n
        for q, o in ((r, -0.035), (r, 0.035), (r - 0.09, 0.03), (r - 0.09, -0.03)):
            verts.append((x + o, y + q * math.sin(a), z + q * math.cos(a)))
    for k in range(n):
        L = TAU * r / n
        for c in range(4):
            c1 = (c + 1) % 4
            faces.append(([k * 4 + c, (k + 1) * 4 + c, (k + 1) * 4 + c1, k * 4 + c1], [(c * 0.08, k * L), (c * 0.08, k * L + L), (c * 0.08 + 0.08, k * L + L), (c * 0.08 + 0.08, k * L)]))
    p.add(verts, faces, "timber", (0.8, 0.7, 0.58))
    if lod == 0:
        verts = []
        faces = []
        for k in range(n + 1):
            a = TAU * k / n
            for o in (-0.03, 0.03):
                verts.append((x + o, y + (r + 0.009) * math.sin(a), z + (r + 0.009) * math.cos(a)))
        for k in range(n):
            faces.append(([k * 2, k * 2 + 1, k * 2 + 3, k * 2 + 2], [(0, k * 0.2), (0.06, k * 0.2), (0.06, k * 0.2 + 0.2), (0, k * 0.2 + 0.2)]))
        p.add(verts, faces, "iron")
    for k in range(spokes):
        a = TAU * k / spokes + 0.1
        d = Vector((0, math.sin(a), math.cos(a)))
        c = Vector(at)
        p.tube([c + d * 0.08, c + d * (r - 0.06)], [0.028, 0.022], [6, 3][lod], tint=(0.85, 0.76, 0.64), caps=False)
    p.tube([(x - 0.13, y, z), (x - 0.06, y, z), (x + 0.06, y, z), (x + 0.13, y, z)], [0.055, 0.09, 0.09, 0.055], [10, 6][lod], tint=(0.72, 0.62, 0.5))


@piece(2, smooth=62)
def cart(p, lod):
    y = 0.72
    for s in (-1, 1):
        wheel(p, lod, (s * 0.78, 0.62, -0.05))
        p.beam((s * 0.42, y - 0.06, -1.05), (s * 0.36, y + 0.0, 2.35), 0.085, 0.1, tint=(0.85, 0.75, 0.62))
    p.tube([(-0.95, 0.62, -0.05), (0.95, 0.62, -0.05)], 0.045, 6, tint=DARK)
    for k in range(6):
        p.box((0.2, 0.035, 2.1), (-0.52 + k * 0.208, y, 0), tint=(p.u(0.8, 1.05), p.u(0.75, 0.95), 0.78), bevel=0.006)
    for s in (-1, 1):
        for k in range(2):
            p.box((0.03, 0.2, 2.1), (s * 0.62, y + 0.14 + k * 0.22, 0), Euler((0, 0, -s * 0.09)), tint=(p.u(0.8, 1.05), p.u(0.75, 0.95), 0.78), bevel=0.006)
        for z in (-0.95, 0, 0.95):
            p.box((0.05, 0.56, 0.06), (s * 0.655, y + 0.2, z), Euler((0, 0, -s * 0.09)), tint=DARK)
    p.box((1.24, 0.38, 0.03), (0, y + 0.22, -1.04), layer="planks", tint=(1.1, 1, 0.9))
    p.tube([(-0.42, y, 2.15), (0.42, y, 2.15)], 0.035, 5, tint=DARK)
    # The load: sacks, two deep, held by a rope over them.
    for x, z, yaw in ((-0.28, -0.6, 0.2), (0.3, -0.5, -0.3), (-0.2, 0.1, 0.5), (0.28, 0.25, 0.1)):
        sack(p, lod, (x, y + 0.02, z), yaw, 0.85)
    sack(p, lod, (0.02, y + 0.3, -0.45), 1.35, 0.85)
    if lod == 0:
        sack(p, lod, (-0.05, y + 0.28, 0.12), 1.75, 0.8)
        p.tube([(-0.62, y + 0.42, -0.15), (-0.45, y + 0.5, -0.15), (0.0, y + 0.62, -0.16), (0.42, y + 0.5, -0.15), (0.62, y + 0.42, -0.15)], 0.014, 4, "straw", HEMP, caps=False)


def sack(p, lod, at, yaw=0.0, s=1.0, lying=True):
    """A stuffed sack, tied at its neck."""
    keep = p.m
    p.m = keep @ Matrix.Translation(at) @ Matrix.Rotation(yaw, 4, "Y") @ Matrix.Scale(s, 4)
    n, rows = [14, 7][lod], [9, 4][lod]
    def prof(t):
        if t < 0.86:
            return 0.27 * min(1, t / 0.12) ** 0.45 * min(1, (0.93 - t) / 0.22) ** 0.6
        return 0.075 + 0.95 * max(0, t - 0.9)

    seed = p.u(0, 50)

    def skin(u, v):
        a = u * TAU
        q = (math.cos(a) * 1.5 + seed, v * 3.4, math.sin(a) * 1.5)
        gather = max(0, v - 0.62) / 0.38
        r = max(0.02, prof(v)) * (1 + 0.38 * fbm(q, 3) + 0.13 * gather * math.sin(a * 8 + seed))
        # Square shoulders: a stuffed bag, not a jar.
        k = 1 / (abs(math.sin(a)) ** 3.2 + abs(math.cos(a)) ** 3.2) ** (1 / 3.2)
        x, z = r * k * 1.12 * math.sin(a), r * k * 0.72 * math.cos(a)
        if lying:
            sag = 0.05 * math.sin(v * 9 + seed)
            return (x + sag, max(0.0, 0.17 + z * (1 if z > 0 else 0.9) - 0.07 * gather), -0.42 + 0.84 * v)
        return (x + 0.05 * math.sin(v * 5 + seed), 0.74 * v - 0.03 * gather, z * 1.15)

    def burlap(c):
        g = round(0.9 + 0.12 * fbm((c.x * 2, c.y * 2, c.z * 2), 2), 2)
        return (0.74 * g, 0.655 * g, 0.52 * g)

    p.sheet(skin, n, rows, "canvas", burlap)
    if lod == 0:
        c = [(0.09 * math.cos(a), (0.11 + 0.06 * math.sin(a)) if lying else 0.645, (0.335 if lying else 0) + (0 if lying else 0.08 * math.sin(a))) for a in np.linspace(0, TAU, 8)]
        p.tube(c, 0.012, 4, "straw", HEMP, caps=False)
    p.m = keep


@piece(2, smooth=80)
def sacks(p, lod):
    sack(p, lod, (-0.3, 0, 0.0), 0.2)
    sack(p, lod, (0.28, 0, 0.05), -0.15)
    sack(p, lod, (0.0, 0.34, 0.0), 0.35)
    sack(p, lod, (0.1, -0.02, -0.75), 0.6, 1.0, False)
    sack(p, lod, (0.72, -0.02, -0.3), 1.6, 0.92, False)


def jar(p, lod, at, s=1.0, tint=(1, 1, 1), handles=True):
    tint = (tint[0] * 0.86, tint[1] * 0.93, tint[2])
    n = [16, 8][lod]
    prof = [(0.05, 0.0), (0.09, 0.03), (0.17, 0.2), (0.215, 0.4), (0.2, 0.55), (0.12, 0.68), (0.07, 0.74), (0.062, 0.82), (0.085, 0.86), (0.07, 0.86), (0.05, 0.8)]
    if lod:
        prof = prof[1::2]
    keep = p.m
    p.m = keep @ Matrix.Translation(at) @ Matrix.Rotation(p.u(0, 6), 4, "Y") @ Matrix.Scale(s, 4)
    p.lathe(prof, n, "clay", tint)
    if handles and lod == 0:
        for k in (-1, 1):
            p.tube([(k * 0.06, 0.8, 0), (k * 0.15, 0.8, 0), (k * 0.17, 0.72, 0), (k * 0.15, 0.62, 0)], 0.014, 5, "clay", tint, caps=False)
    p.m = keep


@piece(2)
def jars(p, lod):
    jar(p, lod, (0, 0, 0), 1.0)
    jar(p, lod, (0.42, 0, 0.12), 0.86, (1.12, 1.02, 0.92))
    jar(p, lod, (0.15, 0, 0.42), 0.7, (0.9, 0.86, 0.84))
    jar(p, lod, (-0.36, 0, 0.26), 0.78, (1.2, 1.15, 1.05))
    if lod == 0:
        p.m = Matrix.Translation((-0.3, 0.13, -0.42)) @ Euler((1.45, 0.7, 0)).to_matrix().to_4x4()
        jar(p, lod, (0, -0.2, 0), 0.72)
        p.m = Matrix.Identity(4)


@piece(2)
def woodpile(p, lod):
    r = 0.085
    for row in range(5):
        for k in range(8 - row):
            x = (k - (7 - row) / 2) * r * 2.05 + p.u(-0.012, 0.012)
            y = r + row * r * 1.76
            s = p.u(0.8, 1.08)
            L = p.u(0.5, 0.6)
            t = p.u(1.0, 1.7)
            if lod and p.u(0, 1) < 0.0:
                continue
            p.tube([(x, y, -L), (x + p.u(-0.01, 0.01), y, L)], [r * s, r * s * p.u(0.86, 1)], [8, 5][lod], "bark", (t, t * 0.95, t * 0.86), caps=False)
            for e in (-1, 1):
                p.tube([(x, y, e * L), (x, y, e * (L + 0.004))], [r * s * 0.97, r * s * 0.95], [8, 5][lod], "timber", (1.3, 1.1, 0.82))
    if lod == 0:
        for s in (-1, 1):
            p.beam((s * 0.78, -0.1, 0.3), (s * 0.74, 0.9, 0.3), 0.06, tint=DARK)
            p.beam((s * 0.78, -0.1, -0.3), (s * 0.74, 0.9, -0.3), 0.06, tint=DARK)


def spear(p, lod, a, b):
    a, b = Vector(a), Vector(b)
    d = (b - a).normalized()
    p.tube([a, b], [0.016, 0.014], [6, 3][lod], tint=(0.9, 0.78, 0.6), caps=False)
    side = d.cross(Vector((0, 0, 1))).normalized()
    c, t = b + d * 0.1, b + d * 0.3
    for w in (side, d.cross(side)):
        k = 0.032 if w is side else 0.008
        p.add([b, c + w * k, t, c - w * k], [([0, 1, 2, 3], [(0, 0), (0.1, 0.1), (0, 0.3), (0.05, 0.1)])], "iron", (2.3, 2.3, 2.35))


def sword(p, lod, m, L=0.78):
    keep = p.m
    p.m = keep @ m
    p.add([(-0.024, 0, 0.0), (0, 0, 0.005), (0.024, 0, 0), (0, 0, -0.005), (-0.017, L, 0), (0, L, 0.003), (0.017, L, 0), (0, L, -0.003), (0, L + 0.08, 0)],
          [([a, b, b + 4, a + 4], [(0, 0), (0.03, 0), (0.03, L), (0, L)]) for a, b in ((0, 1), (1, 2), (2, 3), (3, 0))] + [([a, b, 8], [(0, 0), (0.03, 0), (0, 0.1)]) for a, b in ((4, 5), (5, 6), (6, 7), (7, 4))], "iron", (2.4, 2.4, 2.45))
    p.box((0.2, 0.025, 0.03), (0, -0.01, 0), layer="iron", tint=(1.6, 1.4, 1.1), bevel=0.006)
    p.tube([(0, -0.02, 0), (0, -0.13, 0)], 0.015, 6, "bark", (0.9, 0.6, 0.4))
    lathe_ball(p, (0, -0.15, 0), 0.028, tint=(1.6, 1.4, 1.1), sides=6)
    p.m = keep


def shield_kite(p, lod, m):
    keep = p.m
    p.m = keep @ m

    def face(u, v):
        t = v
        w = 0.29 * (math.sqrt(max(0, 1 - (1 - t / 0.3) ** 2)) if t < 0.3 else 1 - ((t - 0.3) / 0.7) ** 1.9)
        x = (u * 2 - 1) * max(w, 0.004)
        return (x, 0.45 - 1.05 * t, 0.11 * (1 - (x / 0.3) ** 2))

    p.sheet(face, [8, 4][lod], [12, 6][lod], "canvas", (1.05, 0.98, 0.88), dye=lambda i, j: (abs(i + 0.5 - [4, 2][lod]) > [1, 1][lod]) and not (j in ([3, 4] if lod == 0 else [2])), flip=True)
    p.box((0.05, 0.05, 0.03), (0, 0.13, 0.12), layer="iron", tint=(1.5, 1.4, 1.2))
    p.m = keep


def shield_round(p, lod, m):
    keep = p.m
    p.m = keep @ m @ Matrix.Rotation(math.pi / 2, 4, "X")
    n = [18, 9][lod]
    p.lathe([(0.33, 0.0), (0.31, 0.02), (0.18, 0.075)], n, "canvas", (1, 1, 1), dye=True)
    p.lathe([(0.18, 0.075), (0.075, 0.095)], n, "canvas", (1.1, 1.0, 0.85))
    p.lathe([(0.075, 0.09), (0.06, 0.12), (0.03, 0.14), (0.002, 0.145)], n, "iron", (1.9, 1.6, 1.1))
    p.lathe([(0.335, -0.01), (0.345, 0.0), (0.335, 0.014), (0.32, 0.016)], n, "iron", (1.4, 1.25, 1.0))
    p.m = keep


@piece(2)
def rack(p, lod):
    """Spears, swords and shields on a trestle."""
    for s in (-1, 1):
        p.beam((s * 0.85, 0, 0.32), (s * 0.85, 1.28, -0.02), 0.07, tint=DARK)
        p.beam((s * 0.85, 0, -0.32), (s * 0.85, 1.28, 0.02), 0.07, tint=DARK)
        p.beam((s * 0.85, 0.35, -0.24), (s * 0.85, 0.35, 0.24), 0.05, tint=DARK)
    p.beam((-1.0, 1.24, 0), (1.0, 1.24, 0), 0.075, tint=(0.85, 0.75, 0.62))
    p.beam((-0.9, 0.36, 0.1), (0.9, 0.36, 0.1), 0.06, tint=(0.85, 0.75, 0.62))
    for x in (-0.62, -0.42, -0.24, 0.62, 0.74):
        spear(p, lod, (x + p.u(-0.03, 0.03), 0.02, 0.3), (x + p.u(-0.06, 0.06), p.u(1.95, 2.2), -0.12))
    for x in (0.08, 0.26, 0.44):
        sword(p, lod, Matrix.Translation((x, 1.12, 0.1)) @ Matrix.Rotation(math.pi + p.u(-0.06, 0.06), 4, "Z") @ Matrix.Rotation(0.08, 4, "X"))
    shield_kite(p, lod, Matrix.Translation((-0.55, 0.62, 0.36)) @ Matrix.Rotation(-0.28, 4, "X"))
    shield_round(p, lod, Matrix.Translation((0.62, 0.34, 0.42)) @ Matrix.Rotation(-0.3, 4, "X"))


@piece(2)
def brazier(p, lod):
    n = [14, 8][lod]
    for k in range(3):
        a = TAU * k / 3
        p.tube([(0.36 * math.sin(a), 0, 0.36 * math.cos(a)), (0.2 * math.sin(a), 0.55, 0.2 * math.cos(a)), (0.31 * math.sin(a), 0.98, 0.31 * math.cos(a))], 0.016, 5, "iron")
    p.lathe([(0.1, 0.55), (0.24, 0.62), (0.3, 0.78), (0.31, 0.8), (0.28, 0.79), (0.2, 0.66), (0.01, 0.64)], n, "iron")
    p.lathe([(0.27, 0.74), (0.17, 0.81), (0.02, 0.84)], n, "roof", (0.16, 0.12, 0.1), wobble=0.05)
    for k in range(7 if lod == 0 else 3):
        a = k * 2.4
        p.tube([(0.2 * math.sin(a), 0.8, 0.2 * math.cos(a)), (-0.1 * math.sin(a + 0.5), 0.9 + 0.01 * k, -0.1 * math.cos(a + 0.5))], [0.035, 0.03], 5, "bark", (0.35, 0.28, 0.24))


@piece(2)
def campfire(p, lod):
    for k in range(11):
        a = TAU * k / 11 + p.u(-0.1, 0.1)
        r = p.u(0.46, 0.52)
        s = p.u(0.09, 0.14)
        p.m = Matrix.Translation((r * math.sin(a), s * 0.4, r * math.cos(a))) @ Matrix.Rotation(p.u(0, 6), 4, "Y")
        p.lathe([(s * 0.6, -s * 0.5), (s, 0), (s * 0.8, s * 0.5), (s * 0.3, s * 0.72), (0.002, s * 0.74)], [7, 5][lod], "rock", (0.72, 0.68, 0.66), wobble=0.16)
    p.m = Matrix.Identity(4)
    p.lathe([(0.45, 0.012), (0.25, 0.045), (0.01, 0.07)], 12, "roof", (0.3, 0.28, 0.27), wobble=0.08)
    for k in range(6):
        a = TAU * k / 6 + 0.3
        p.tube([(0.42 * math.sin(a), 0.06, 0.42 * math.cos(a)), (0.03 * math.sin(a + 2), 0.36, 0.03 * math.cos(a + 2))], [0.05, 0.035], [7, 4][lod], "bark", (0.42, 0.34, 0.28))
    if lod == 0:
        # A pot on a tripod.
        for k in range(3):
            a = TAU * k / 3 + 0.8
            p.tube([(0.75 * math.sin(a), 0, 0.75 * math.cos(a)), (-0.03 * math.sin(a), 1.35, -0.03 * math.cos(a))], [0.026, 0.02], 6, tint=DARK)
        p.rope((0, 1.27, 0), (0, 0.86, 0), 0, 0.006, 1)
        p.lathe([(0.01, 0.55), (0.12, 0.56), (0.19, 0.66), (0.185, 0.78), (0.16, 0.83), (0.175, 0.86), (0.15, 0.85), (0.14, 0.78), (0.01, 0.76)], 14, "iron", (0.8, 0.75, 0.7))


@piece(2)
def well(p, lod):
    n = [18, 10][lod]
    p.lathe([(1.02, -0.3), (1.02, 0.72), (1.08, 0.74), (1.08, 0.88), (0.74, 0.88), (0.74, 0.74), (0.72, -0.2)], n, "smallstone", wobble=0.0)
    p.lathe([(0.73, 0.12), (0.01, 0.12)], n, "roof", (0.06, 0.07, 0.08))
    for s in (-1, 1):
        p.beam((s * 0.95, 0.6, 0), (s * 0.9, 2.2, 0), 0.13, tint=(0.85, 0.75, 0.62))
        p.beam((s * 0.93, 1.6, 0), (s * 0.45, 2.1, 0), 0.07, tint=DARK)
    p.beam((-1.15, 2.2, 0), (1.15, 2.2, 0), 0.13, tint=(0.85, 0.75, 0.62))
    p.tube([(-0.92, 1.75, 0), (0.92, 1.75, 0)], 0.07, [9, 5][lod], tint=(0.8, 0.7, 0.58))
    p.rope((0.05, 1.7, 0.06), (0.05, 1.14, 0.06), 0, 0.012, 1)
    p.lathe([(0.13, 0.92), (0.17, 1.16), (0.155, 1.16), (0.12, 0.96), (0.01, 0.96)], [12, 7][lod], "timber", (0.9, 0.78, 0.62), (0.05, 0, 0.06))


@piece(2)
def stall(p, lod):
    """A market stall: trestle table under a striped awning on four posts."""
    n, m = [20, 10][lod], [6, 2][lod]
    k = n // 10
    f = lambda u, v: ((u - 0.5) * 2.7, 2.35 - 0.55 * (1 - v) - 0.13 * math.sin(math.pi * v) - 0.02 * math.cos(u * 4 * TAU) * math.sin(math.pi * v), 1.15 - 2.0 * v)
    p.sheet(f, n, m, "canvas", LINEN, dye=lambda i, j: (i // k) % 2 == 0)

    def valance(u, v):
        g = u * 10 % 1
        return ((u - 0.5) * 2.7, 1.8 - v * (0.13 + 0.1 * math.sqrt(max(0, 1 - (2 * g - 1) ** 2))), 1.16 + 0.02 * v)
    q = [4, 2][lod]
    p.sheet(valance, 10 * q, 1, "canvas", LINEN, dye=lambda i, j: (i // q) % 2 == 0, flip=True)
    for x in (-1.3, 1.3):
        p.tube([(x, 0, 1.1), (x, 1.84, 1.12)], 0.04, [7, 4][lod], tint=WOOD)
        p.tube([(x, 0, -0.82), (x, 2.4, -0.82)], 0.045, [7, 4][lod], tint=WOOD)
    for x in range(4):
        p.box((2.3, 0.04, 0.2), (p.u(-0.02, 0.02), 0.86, -0.1 + x * 0.21), tint=(p.u(0.85, 1.1), p.u(0.8, 1.0), 0.8), bevel=0.006)
    for x in (-0.95, 0.95):
        p.beam((x, 0, -0.12), (x, 0.84, 0.5), 0.06, tint=DARK)
        p.beam((x, 0, 0.55), (x, 0.84, -0.05), 0.06, tint=DARK)
    # Baskets of fruit and grain, folded cloth.
    for i, (x, z, r, c) in enumerate(((-0.85, 0.35, 0.21, (1.5, 0.62, 0.2)), (-0.38, 0.32, 0.2, (0.8, 0.72, 0.3)), (0.08, 0.36, 0.19, (1.35, 1.1, 0.7)), (-0.6, -0.02, 0.18, (0.62, 0.22, 0.2)))):
        p.lathe([(r * 0.75, 0.88), (r, 1.03), (r * 1.03, 1.05), (r * 0.94, 1.03)], [14, 8][lod], "straw", HEMP, (x, 0, z))
        p.lathe([(r * 0.95, 1.02), (r * 0.5, 1.09), (0.01, 1.12)], [10, 6][lod], "clay" if i != 2 else "straw", c, (x, 0, z), wobble=0.05)
    for i in range(4):
        p.box((0.42, 0.055, 0.34), (0.72, 0.91 + i * 0.056, 0.2), Euler((0, p.u(-0.1, 0.1), 0)), "canvas", [(0.7, 0.25, 0.18), (0.95, 0.85, 0.65), (0.2, 0.35, 0.4), (0.8, 0.6, 0.25)][i], 0.02)
    jar(p, lod, (0.75, 0.0, -0.55), 0.9)


@piece(2)
def pole(p, lod):
    """A banner's pole: a dressed spar 5.5 m tall with a yard and gilt finial."""
    n = [8, 5][lod]
    p.tube([(0, -0.4, 0), (0, 2.5, 0), (0, 5.55, 0)], [0.062, 0.055, 0.042], n, tint=(0.95, 0.85, 0.72), rough=0.03)
    p.tube([(-0.62, 5.12, 0.055), (0.62, 5.12, 0.055)], [0.026, 0.022], n, tint=(0.85, 0.74, 0.6))
    for s in (-1, 1):
        lathe_ball(p, (s * 0.64, 5.12, 0.055), 0.042, sides=n)
        p.rope((s * 0.55, 5.13, 0.055), (0, 5.42, 0.02), 0.0, 0.008, 1, 3)
    p.lathe([(0.05, 5.52), (0.062, 5.56), (0.035, 5.6), (0.075, 5.68), (0.03, 5.78), (0.004, 5.98)], n, "iron", BRASS)
    if lod == 0:
        for k in range(7):
            a = TAU * k / 7
            p.m = Matrix.Translation((0.17 * math.sin(a), 0.02, 0.17 * math.cos(a))) @ Matrix.Rotation(a * 3, 4, "Y")
            s = p.u(0.08, 0.13)
            p.lathe([(s, -0.05), (s * 0.95, s * 0.5), (s * 0.4, s), (0.003, s * 1.05)], 6, "rock", (0.85, 0.82, 0.8), wobble=0.15)
        p.m = Matrix.Identity(4)


@piece(2)
def bench(p, lod):
    """Raised planks for those who watch the lists; 3 m long, two steps."""
    for k, (y, z) in enumerate(((0.45, 0.0), (0.9, -0.62))):
        for s in range(2):
            p.box((3.0, 0.05, 0.2), (p.u(-0.03, 0.03), y, z + s * 0.21), tint=(p.u(0.9, 1.1), p.u(0.85, 1.0), 0.82), bevel=0.008)
        for x in (-1.25, 0, 1.25):
            for e in (0.03, 0.2):
                p.box((0.06, y, 0.06), (x, y / 2 - 0.02, z + e), tint=(0.85, 0.76, 0.64))
            p.beam((x, 0.12, z + 0.0), (x, y - 0.06, z + 0.23), 0.035, tint=(0.85, 0.76, 0.64))


# ---- siege engines ------------------------------------------------------------------------
# The clients move them: an arm lies along z in its own frame, its axle at the origin and its
# long end toward -z; the weight hangs from its hinge; a drum turns about x.
OAK, OLD = (0.92, 0.82, 0.68), (0.72, 0.62, 0.5)
TREBUCHET_AXLE, TREBUCHET_ARM, TREBUCHET_HINGE = 4.95, 6.7, 1.9
MANGONEL_AXLE, MANGONEL_ARM = 0.62, 2.25


def lash(p, at, along, r, turns=4, tint=None):
    """Rope wound round a member that runs along a direction."""
    d = Vector(along).normalized()
    s = d.cross(Vector((0.2, 0.9, 0.4))).normalized()
    t = d.cross(s)
    n = 10
    pts = [Vector(at) + d * ((k / n - turns / 2) * 0.052) + (s * math.cos(TAU * k / n) + t * math.sin(TAU * k / n)) * r for k in range(n * turns + 1)]
    p.tube(pts, 0.024, 4, "straw", tint or HEMP, caps=False)


def strap(p, at, along, w, h=None, roll=0.0):
    """An iron band round a squared timber."""
    a, d = Vector(at), Vector(along).normalized()
    p.beam(a - d * 0.04, a + d * 0.04, w + 0.022, (h or w) + 0.022, layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.006, roll=roll)


def peg(p, at, axis, r=0.028, stand=0.05):
    a, d = Vector(at), Vector(axis).normalized()
    p.tube([a, a + d * stand], [r, r * 0.85], 6, "timber", (1.15, 1.02, 0.85))


def coil(p, at, r=0.26, turns=4):
    n = 12
    x, y, z = at
    pts = [(x + (r - 0.012 * k / n) * math.sin(TAU * k / n), y + 0.03 + 0.045 * k / n, z + (r - 0.012 * k / n) * math.cos(TAU * k / n)) for k in range(n * turns + 1)]
    p.tube(pts, 0.026, 5, "straw", HEMP)


def shot(p, lod, at, r=0.24):
    keep = p.m
    p.m = keep @ Matrix.Translation(at) @ Matrix.Rotation(p.u(0, 6), 4, "Y")
    q = p.u(0.92, 1.05)
    p.lathe([(0.02, 0.0), (0.72 * r, 0.16 * r), (r, 0.75 * r), (0.92 * r, 1.35 * r), (0.55 * r, 1.82 * r), (0.02, 1.95 * r)], [11, 7][lod], "rock", (0.95 * q, 0.92 * q, 0.88 * q), wobble=0.06)
    p.m = keep


@piece(2)
def trebuchet(p, lod):
    """The frame of a counterweight trebuchet, thrown toward +z: two trestles on sleepers, the
    trough its stone is dragged through, and what its crew leave lying about."""
    fine = lod == 0
    top = TREBUCHET_AXLE
    for s in (-1, 1):
        p.beam((s * 1.15, 0.16, -3.3), (s * 1.15, 0.16, 3.1), 0.3, tint=OAK)
        for e in (-1, 1):
            a, b = Vector((s * 1.12, 0.22, e * 1.85)), Vector((s * 0.86, top - 0.08, e * 0.12))
            p.beam(a, b, 0.25, tint=OAK)
            if fine:
                strap(p, a.lerp(b, 0.93), b - a, 0.25)
                for t in (0.36, 0.66):
                    peg(p, a.lerp(b, t) + Vector((s * 0.12, 0, 0)), (s, 0, 0), 0.03)
        for y, w in ((1.75, 0.17), (3.2, 0.15)):
            z = 1.85 * (1 - (y - 0.22) / (top - 0.3)) + 0.22
            x = s * (1.12 - 0.26 * (y - 0.22) / (top - 0.3))
            p.beam((x + s * 0.05, y, -z), (x + s * 0.05, y, z), w, tint=OLD)
            if fine:
                for e in (-1, 1):
                    lash(p, (x + s * 0.03, y, e * (z - 0.22)), (0, 1, -e * 0.38), 0.19, 3)
        # Crossed braces between sleeper and rail.
        p.beam((s * 1.17, 0.3, -1.5), (s * 1.1, 1.75, 0.95), 0.12, tint=OLD)
        p.beam((s * 1.2, 0.3, 1.5), (s * 1.13, 1.75, -0.95), 0.12, tint=OLD)
        # Shores to the side, footed on the long cross sill.
        p.beam((s * 2.35, 0.16, 0), (s * 1.02, 3.1, 0), 0.17, tint=OAK)
        p.box((0.4, 0.44, 0.5), (s * 0.84, top, 0), layer="timber", tint=OLD, bevel=0.03)
        if fine:
            for e in (-0.19, 0.19):
                p.box((0.425, 0.46, 0.06), (s * 0.84, top, e), layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.006)
            for z in (-3.0, 2.8):
                peg(p, (s * 1.15, 0.31, z), (0, 1, 0), 0.04, 0.07)
    for z in (-3.05, -1.85, 1.85, 2.85):
        p.beam((-1.5, 0.13, z), (1.5, 0.13, z), 0.25, tint=OLD)
    p.beam((-2.6, 0.1, 0), (2.6, 0.1, 0), 0.26, tint=OLD)
    for z in (-1.12, 1.12):
        p.beam((-1.05, 1.75, z), (1.05, 1.75, z), 0.14, tint=OLD)
    p.tube([(-1.16, top, 0), (1.16, top, 0)], 0.1, [12, 6][lod], "iron", (1.0, 0.95, 0.9))
    # The trough: greased boards with a kerb either side.
    for k in range(3 if fine else 1):
        w = 0.21 if fine else 0.64
        p.box((w, 0.06, 5.6), ((k - 1) * 0.215 if fine else 0, 0.3, -0.35), layer="planks", tint=(p.u(0.8, 1.0), p.u(0.75, 0.92), 0.78), bevel=0.006)
    for s in (-1, 1):
        p.box((0.07, 0.14, 5.6), (s * 0.35, 0.36, -0.35), tint=OAK)
    # A deck for the men at the windlass.
    for k in range(6 if fine else 1):
        w, x = (0.36, -0.92 + k * 0.37) if fine else (2.2, 0)
        p.box((w, 0.05, 0.95), (x, 0.33, -3.3), layer="planks", tint=(p.u(0.8, 1.05), p.u(0.75, 0.95), 0.78), bevel=0.006)
    for s in (-1, 1):
        p.beam((s * 1.02, 0.2, -2.7), (s * 1.02, 1.02, -2.7), 0.2, tint=OLD)
        p.beam((s * 1.02, 0.25, -2.0), (s * 1.02, 0.85, -2.62), 0.11, tint=OLD)
    if fine:
        # Rungs up one trestle to grease the axle.
        for k in range(9):
            t = 0.12 + k * 0.088
            a = Vector((1.2, 0.22, 1.85)).lerp(Vector((0.96, top - 0.08, 0.12)), t)
            p.tube([a + Vector((-0.06, 0, -0.2)), a + Vector((0.16, 0, 0.2))], 0.024, 5, tint=(1.05, 0.95, 0.8))
        coil(p, (-0.75, 0.36, -3.32), 0.25, 4)
        coil(p, (1.75, 0.0, 0.62), 0.3, 5)
        for k, (x, z) in enumerate(((-1.62, 1.0), (-1.5, 1.2))):
            p.beam((x, 0.05 + k * 0.02, -0.9 - k * 0.1), (x - 0.12, 0.06, z), 0.055, tint=(1.1, 0.98, 0.82))
        p.tube([(0.62, 0.38, -3.4), (0.98, 0.4, -3.05)], 0.02, 5, tint=(1.1, 0.98, 0.82))
        p.box((0.13, 0.13, 0.24), (0.6, 0.43, -3.42), Euler((0, 0.8, 0)), tint=OLD)
    for x, y, z in ((1.72, 0, -1.55), (2.12, 0, -1.3), (1.98, 0, -1.78), (1.94, 0.36, -1.53), (-1.75, 0, 1.75))[: 5 if fine else 3]:
        shot(p, lod, (x, y, z), 0.23)


@piece(2, ground=False)
def trebuchet_arm(p, lod):
    """The beam: a spliced spar bound with rope and iron, a forked short end for the weight."""
    n = [10, 6][lod]
    tip, butt = -TREBUCHET_ARM, TREBUCHET_HINGE
    p.tube([(0, 0, tip), (0, 0, -3.4), (0, 0, -0.5), (0, 0, butt)], [0.09, 0.145, 0.21, 0.23], n, tint=OAK, rough=0.03)
    # Two fishes stiffen it over the axle.
    for s in (-1, 1):
        p.beam((s * 0.2, 0, -1.9), (s * 0.23, 0, butt - 0.1), 0.13, 0.26, tint=OLD)
        p.beam((s * 0.3, 0.0, butt - 0.5), (s * 0.3, 0.0, butt + 0.22), 0.1, 0.3, tint=OLD)
    p.box((0.86, 0.5, 0.42), (0, 0, 0), layer="timber", tint=OLD, bevel=0.03)
    p.tube([(-0.62, 0, butt), (0.62, 0, butt)], 0.055, [8, 5][lod], "iron")
    # The prong the sling slips from.
    p.tube([(0, 0, tip + 0.05), (0, 0.03, tip - 0.16), (0, 0.07, tip - 0.3)], [0.05, 0.03, 0.016], 6, "iron", (1.1, 1.05, 1.0))
    if lod == 0:
        for z in (-0.75, -1.5, -2.3, -3.2, -4.2, -5.3, -6.2):
            r = 0.21 + (z + 0.5) * 0.022
            if z > -2:
                p.beam((0, 0, z - 0.04), (0, 0, z + 0.04), 0.58 if z > -2 else 2 * r, 0.36, layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.008)
            else:
                lash(p, (0, 0, z), (0, 0, 1), r + 0.02, 5)
        for z in (0.75, 1.3):
            p.beam((0, 0, z - 0.04), (0, 0, z + 0.04), 0.62, 0.38, layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.008)


@piece(2, ground=False)
def trebuchet_weight(p, lod):
    """The weight: an ironbound box of stones and earth, hung from the hinge at the origin."""
    for s in (-1, 1):
        for e in (-1, 1):
            p.beam((s * 0.5, 0.04, 0), (s * 0.56, -0.75, e * 0.5), 0.1, 0.07, tint=OLD)
        p.box((0.1, 0.16, 0.2), (s * 0.5, 0.0, 0), layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.01)
    boards = 6 if lod == 0 else 1
    for s in (-1, 1):
        for k in range(boards):
            h = 1.32 / boards
            y = -0.66 - (k + 0.5) * h
            t = (p.u(0.85, 1.05), p.u(0.78, 0.95), 0.8)
            p.box((1.42, h - 0.012, 0.07), (0, y, s * 0.64), layer="planks", tint=t, bevel=0.008)
            p.box((0.07, h - 0.012, 1.24), (s * 0.68, y, 0), layer="planks", tint=t, bevel=0.008)
        for e in (-1, 1):
            p.box((0.13, 1.42, 0.13), (s * 0.68, -1.33, e * 0.64), tint=OLD, bevel=0.02)
    p.box((1.36, 0.1, 1.28), (0, -1.98, 0), layer="planks", tint=OLD)
    for y in (-0.8, -1.33, -1.86) if lod == 0 else (-1.33,):
        for s in (-1, 1):
            p.box((1.5, 0.075, 0.018), (0, y, s * 0.71), layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.004)
            p.box((0.018, 0.075, 1.42), (s * 0.755, y, 0), layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.004)
    p.lathe([(0.64, -0.82), (0.5, -0.68), (0.2, -0.58), (0.02, -0.56)], 10, "roof", (0.75, 0.68, 0.6), wobble=0.1)
    if lod == 0:
        for k in range(8):
            a = k * 2.4
            shot(p, 1, (0.4 * math.sin(a) * (0.4 + 0.08 * k), -0.76, 0.38 * math.cos(a) * (0.4 + 0.08 * k)), p.u(0.1, 0.17))


@piece(2, ground=False)
def sling_pouch(p, lod):
    """The sling's leather pouch, its cords toward +y, a stone's bed at the origin."""
    n, m = [10, 5][lod], [5, 3][lod]

    def skin(u, v):
        x, z = (u - 0.5) * 2, (v - 0.5) * 2
        return (0.33 * x * (1 - 0.25 * z * z), -0.2 + 0.24 * x * x + 0.1 * z * z, 0.24 * z)

    p.sheet(skin, n, m, "bark", (0.95, 0.62, 0.42), flip=True)
    if lod == 0:
        for s in (-1, 1):
            p.tube([(s * 0.33, 0.05, -0.18), (s * 0.35, 0.09, 0), (s * 0.33, 0.05, 0.18)], 0.018, 5, "straw", HEMP)


@piece(1, ground=False, reach=0.5)
def cord(p, lod):
    """A rope 1 m along +y, stretched between moving parts."""
    p.tube([(0, 0, 0), (0, 0.5, 0), (0, 1, 0)], 0.024, 5, "straw", HEMP, caps=False)


@piece(2, ground=False)
def windlass(p, lod):
    """A drum on its bearings with rope wound on it and capstan bars through its ends, turning
    about x. 2.6 m long."""
    p.tube([(-1.3, 0, 0), (1.3, 0, 0)], 0.115, [12, 6][lod], tint=OAK)
    if lod == 0:
        pts = [((k / 12 - 4) * 0.052, 0.14 * math.sin(TAU * k / 12), 0.14 * math.cos(TAU * k / 12)) for k in range(12 * 8 + 1)]
        p.tube(pts, 0.026, 4, "straw", HEMP, caps=False)
    else:
        p.tube([(-0.24, 0, 0), (0.24, 0, 0)], 0.155, 7, "straw", HEMP)
    for s in (-1, 1):
        for k in range(2):
            a = k * math.pi / 2 + 0.4
            d = Vector((0, math.sin(a), math.cos(a))) * 0.62
            x = Vector((s * (1.2 - 0.1 * k), 0, 0))
            p.tube([x - d, x + d], 0.034, 6, tint=(1.1, 0.98, 0.82))
        p.tube([(s * 1.07, 0, 0), (s * 0.97, 0, 0)], 0.135, [12, 6][lod], "iron", (0.9, 0.85, 0.8))


@piece(2)
def mangonel(p, lod):
    """The carriage of a mangonel, thrown toward +z: an ironbound bed on four solid wheels, the
    twisted skein its arm springs from and the padded beam that stops it."""
    fine = lod == 0
    for s in (-1, 1):
        p.beam((s * 0.7, 0.52, -1.85), (s * 0.7, 0.52, 1.85), 0.22, 0.28, tint=OAK)
        p.beam((s * 0.7, 0.6, 0.42), (s * 0.7, 2.12, 0.42), 0.2, 0.26, tint=OAK)
        p.beam((s * 0.7, 0.62, 1.6), (s * 0.7, 1.9, 0.55), 0.15, tint=OLD)
        p.beam((s * 0.7, 0.62, -0.6), (s * 0.7, 1.35, 0.32), 0.12, tint=OLD)
        for z in (-1.25, 1.25):
            wheel(p, lod, (s * 0.97, 0.42, z), 0.42, 6)
        # The skein's washers, wedged against the cheeks.
        p.tube([(s * 0.8, MANGONEL_AXLE, 0.05), (s * 0.94, MANGONEL_AXLE, 0.05)], 0.2, [14, 7][lod], "iron", (0.95, 0.9, 0.85))
        p.beam((s * 0.93, MANGONEL_AXLE - 0.17, 0.05), (s * 0.93, MANGONEL_AXLE + 0.17, 0.05), 0.05, layer="iron", tint=(0.8, 0.75, 0.7))
        if fine:
            for z in (-1.7, -0.55, 0.9, 1.72):
                strap(p, (s * 0.7, 0.52, z), (0, 0, 1), 0.22, 0.28)
            strap(p, (s * 0.7, 1.86, 0.42), (0, 1, 0), 0.2, 0.26)
            for z in (0.36, 0.48):
                peg(p, (s * 0.8, 2.02, z), (s, 0, 0))
            peg(p, (s * 0.77, 1.35, 0.72), (s, 0, 0))
    for z in (-1.72, 0.95, 1.7):
        p.beam((-0.8, 0.52, z), (0.8, 0.52, z), 0.2, tint=OLD)
    for z in (-1.25, 1.25):
        p.tube([(-1.08, 0.42, z), (1.08, 0.42, z)], 0.055, [8, 5][lod], tint=OLD)
    p.beam((-0.88, 2.06, 0.42), (0.88, 2.06, 0.42), 0.27, tint=OAK)
    # A hide stuffed with straw takes the blow.
    p.box((1.05, 0.4, 0.2), (0, 1.98, 0.26), layer="bark", tint=(0.95, 0.62, 0.42), bevel=0.08)
    if fine:
        for x in (-0.4, 0, 0.4):
            p.tube([(x, 1.76, 0.2), (x, 1.98, 0.14), (x, 2.2, 0.22), (x, 2.24, 0.42), (x, 1.9, 0.6), (x, 1.76, 0.4), (x, 1.76, 0.2)], 0.016, 4, "straw", HEMP, caps=False)
    for k in range(5 if fine else 1):
        r = 0.052 if fine else 0.15
        a = TAU * k / 5
        o = 0.085 if fine else 0
        pts = [(x, MANGONEL_AXLE + o * math.sin(a + x * 3.2), 0.05 + o * math.cos(a + x * 3.2)) for x in np.linspace(-0.78, 0.78, 9 if fine else 2)]
        p.tube(pts, r, [6, 7][lod], "straw", HEMP, caps=False)
    for s in (-1, 1):
        p.beam((s * 0.7, 0.6, -1.5), (s * 0.7, 0.92, -1.5), 0.16, tint=OLD)
    if fine:
        for k in range(3):
            p.box((1.2, 0.045, 0.24), (0, 0.65, 1.02 + k * 0.255), layer="planks", tint=(p.u(0.8, 1.0), p.u(0.75, 0.92), 0.78), bevel=0.006)
        coil(p, (0.3, 0.67, 1.3), 0.2, 3)
    for x, y, z in ((1.42, 0, -0.35), (1.62, 0, -0.02), (1.7, 0, -0.42), (1.58, 0.24, -0.26))[: 4 if fine else 2]:
        shot(p, lod, (x, y, z), 0.16)


@piece(2, ground=False)
def mangonel_arm(p, lod):
    """The arm with its spoon."""
    L = MANGONEL_ARM
    p.tube([(0, 0, 0.18), (0, 0, -0.4), (0, 0, -L + 0.2)], [0.125, 0.11, 0.075], [9, 5][lod], tint=OAK, rough=0.02)
    p.lathe([(0.03, -0.12), (0.2, -0.05), (0.28, 0.08), (0.25, 0.09), (0.16, 0.0), (0.01, -0.04)], [14, 7][lod], "timber", OLD, (0, 0.06, -L))
    if lod == 0:
        for z in (-0.32, -1.2, -1.75):
            lash(p, (0, 0, z), (0, 0, 1), 0.115 + 0.018 * z, 4)
        p.beam((0, -0.02, -L + 0.42), (0, -0.02, -L + 0.16), 0.17, 0.08, layer="iron", tint=(0.9, 0.85, 0.8), bevel=0.01)


# ---- building details: their back lies on z = 0, the wall's face -------------------------
def arch_ring(p, w, spring, layer, tint, depth=0.09, ring=0.2, lod=0, sill=True, y0=0.0, segs=None):
    """Dressed jambs and voussoirs round an opening w wide whose arch springs at `spring`."""
    r = w / 2
    n = segs or [9, 5][lod]
    for s in (-1, 1):
        k = 3 if lod == 0 and spring - y0 > 0.5 else 1
        for i in range(k):
            h = (spring - y0) / k
            grow = 0.035 if i % 2 == 0 and k > 1 else 0
            p.box((ring + grow, h - 0.012, depth), (s * (r + (ring + grow) / 2), y0 + h * (i + 0.5), depth / 2), layer=layer, tint=tuple(t * p.u(0.92, 1.06) for t in tint), bevel=0.014)
    for i in range(n):
        a0, a1 = math.pi * i / n + 0.012, math.pi * (i + 1) / n - 0.012
        key = ring * (1.22 if i == n // 2 else 1)
        V = []
        for z in (0.0, depth * (1.2 if i == n // 2 else 1)):
            for a, q in ((a0, r), (a1, r), (a1, r + key), (a0, r + key)):
                # A slight point: the Levantine arch.
                V.append((math.cos(a) * q, spring + math.sin(a) * q * 1.12, z))
        F = [([4, 7, 6, 5], None), ([0, 4, 5, 1], None), ([3, 2, 6, 7], None), ([1, 5, 6, 2], None), ([0, 3, 7, 4], None)]
        p.add(V, [([*f][::-1], [(V[j][0] + i, V[j][1] + V[j][2]) for j in f][::-1]) for f, _ in F], layer, tuple(t * p.u(0.9, 1.07) for t in tint))
    if sill:
        p.box((w + ring * 2 + 0.08, 0.11, depth + 0.07), (0, y0 - 0.055, (depth + 0.07) / 2), layer=layer, tint=tint, bevel=0.016)


def dark_back(p, w, spring, y0=0.0, z=0.012, tint=(0.05, 0.045, 0.04)):
    r = w / 2
    n = 8
    V = [(-r, y0, z), (r, y0, z)] + [(math.cos(math.pi * i / n) * r, spring + math.sin(math.pi * i / n) * r * 1.12, z) for i in range(n + 1)]
    p.add(V, [(list(range(len(V))), [(v[0], v[1]) for v in V])], "roof", tint)


# Dressed blocks take the plaster layer: it has no courses of its own.
STONE = (0.97, 0.93, 0.87)


@piece(2, ground=False, reach=0.5)
def window_arch(p, lod):
    """A small arched window with a wooden lattice, 0.7 × 1.15 m."""
    arch_ring(p, 0.62, 0.72, "plaster", STONE, 0.1, 0.17, lod)
    dark_back(p, 0.62, 0.72)
    if lod == 0:
        for k in range(5):
            x = -0.24 + k * 0.12
            p.box((0.024, 0.98 - abs(k - 2) * 0.07, 0.024), (x, 0.49 - abs(k - 2) * 0.035, 0.035), tint=DARK, bevel=0)
        for k in range(6):
            p.box((0.6, 0.022, 0.02), (0, 0.1 + k * 0.15, 0.045), tint=DARK, bevel=0)


@piece(2, ground=False, reach=0.5)
def window_shutter(p, lod):
    """A square window under a timber lintel, its shutters ajar."""
    p.box((1.1, 0.15, 0.13), (0, 1.03, 0.055), tint=DARK, bevel=0.012)
    p.box((1.0, 0.1, 0.15), (0, -0.05, 0.06), layer="plaster", tint=STONE, bevel=0.015)
    for s in (-1, 1):
        p.box((0.1, 0.96, 0.08), (s * 0.4, 0.48, 0.035), layer="plaster", tint=STONE, bevel=0.01)
    p.add([(-0.36, 0, 0.012), (0.36, 0, 0.012), (0.36, 0.96, 0.012), (-0.36, 0.96, 0.012)], [([0, 1, 2, 3], [(0, 0), (0.7, 0), (0.7, 1), (0, 1)])], "roof", (0.05, 0.045, 0.04))
    if lod == 0:
        for s, t in ((-1, 0.35), (1, 0.95)):
            p.m = Matrix.Translation((s * 0.37, 0.48, 0.07)) @ Matrix.Rotation(s * (math.pi - t) if t < 0.5 else s * 0.5, 4, "Y")
            for k in range(3):
                p.box((0.112, 0.92, 0.026), (-s * (0.06 + k * 0.116), 0, 0), tint=(0.62 + 0.1 * k, 0.6, 0.52), bevel=0.005)
        p.m = Matrix.Identity(4)
    else:
        p.box((0.7, 0.92, 0.02), (0, 0.48, 0.02), layer="planks", tint=(0.6, 0.55, 0.48), bevel=0)


@piece(2, ground=False, reach=0.5)
def window_pair(p, lod):
    """Twin lights on a colonnette under one hood."""
    for s in (-1, 1):
        p.m = Matrix.Translation((s * 0.4, 0, 0))
        arch_ring(p, 0.52, 0.95, "plaster", STONE, 0.11, 0.13, lod, sill=False, segs=[7, 5][lod])
        dark_back(p, 0.52, 0.95)
    p.m = Matrix.Identity(4)
    p.tube([(0, 0.05, 0.12), (0, 0.88, 0.12)], 0.055, [10, 5][lod], "plaster", (1.05, 1.02, 0.97))
    p.box((0.2, 0.1, 0.2), (0, 0.93, 0.1), layer="plaster", tint=STONE)
    p.box((1.75, 0.12, 0.2), (0, -0.06, 0.09), layer="plaster", tint=STONE)


@piece(2, ground=False, reach=0.5)
def slit(p, lod):
    """An arrow loop splayed in dressed blocks."""
    for s in (-1, 1):
        for k in range(4 if lod == 0 else 1):
            h = 1.5 / (4 if lod == 0 else 1)
            p.box((0.24 + 0.08 * (k % 2), h - 0.015, 0.07), (s * (0.17 + 0.04 * (k % 2)), h * (k + 0.5), 0.02), layer="plaster", tint=tuple(t * p.u(0.94, 1.06) for t in STONE), bevel=0.012)
    p.add([(-0.06, 0, 0.012), (0.06, 0, 0.012), (0.06, 1.5, 0.012), (-0.06, 1.5, 0.012)], [([0, 1, 2, 3], [(0, 0), (0.1, 0), (0.1, 1), (0, 1)])], "roof", (0.04, 0.035, 0.03))
    p.box((0.72, 0.2, 0.08), (0, 1.6, 0.025), layer="plaster", tint=STONE, bevel=0.012)
    p.box((0.72, 0.14, 0.1), (0, -0.07, 0.03), layer="plaster", tint=STONE, bevel=0.012)


def door_leaf(p, lod, w, h, tint, arch=False):
    n = 6
    for k in range(n):
        x = -w / 2 + w * (k + 0.5) / n
        top = h + (math.sqrt(max(0, 1 - (2 * x / w) ** 2)) * w / 2 * 1.12 if arch else 0)
        p.box((w / n - 0.012, top, 0.05), (x, top / 2, 0.035), tint=tuple(t * p.u(0.88, 1.1) for t in tint), bevel=0.008 if lod == 0 else 0)
    if lod == 0:
        for y in (0.35, h * 0.55, h - 0.15):
            p.box((w - 0.08, 0.07, 0.02), (0, y, 0.068), layer="iron", bevel=0.004)
            for k in range(n):
                lathe_ball(p, (-w / 2 + w * (k + 0.5) / n, y, 0.08), 0.02, tint=(1, 1, 1), sides=5)
        p.tube([(w * 0.28 + 0.07 * math.cos(a), 1.05 + 0.07 * math.sin(a), 0.085) for a in np.linspace(0, TAU, 9)], 0.01, 4, "iron", caps=False)


@piece(2, ground=False, reach=0.6)
def door_arch(p, lod):
    """A studded door under a stone arch, 1.25 × 2.5 m, with its step."""
    arch_ring(p, 1.24, 1.72, "plaster", STONE, 0.13, 0.24, lod, sill=False)
    dark_back(p, 1.24, 1.72)
    door_leaf(p, lod, 1.24, 1.72, (0.66, 0.54, 0.42), True)
    p.box((1.7, 0.22, 0.42), (0, -0.09, 0.2), layer="plaster", tint=STONE, bevel=0.03)


@piece(2, ground=False, reach=0.6)
def door_plain(p, lod):
    """A plank door under a heavy lintel, limewashed blue-green as the villages do."""
    for s in (-1, 1):
        p.box((0.2, 2.1, 0.09), (s * 0.62, 1.05, 0.035), layer="plaster", tint=STONE, bevel=0.015)
    p.box((1.6, 0.22, 0.16), (0, 2.2, 0.06), tint=(0.7, 0.58, 0.45), bevel=0.02)
    door_leaf(p, lod, 1.04, 2.1, (0.62, 0.6, 0.52))
    p.box((1.5, 0.2, 0.36), (0, -0.09, 0.17), layer="plaster", tint=STONE, bevel=0.03)


@piece(2, ground=False, reach=0.4)
def viga(p, lod):
    """The end of a roof beam."""
    p.tube([(0, 0, -0.1), (0, 0, 0.34)], [0.085, 0.08], [8, 5][lod], tint=(0.78, 0.66, 0.54))


@piece(2, ground=False, reach=1.0)
def awning(p, lod):
    """A striped awning over a door on two raking poles; 2.2 m wide, 1.4 m out, at 2.5 m."""
    n, m = [16, 8][lod], [6, 2][lod]
    f = lambda u, v: ((u - 0.5) * 2.2, 2.55 - 0.5 * v - 0.12 * math.sin(math.pi * v) - 0.02 * math.cos(u * 3 * TAU) * v, 0.02 + 1.42 * v)
    p.sheet(f, n, m, "canvas", LINEN, dye=lambda i, j: (i // (n // 8)) % 2 == 0, flip=True)

    def valance(u, v):
        g = u * 8 % 1
        return ((u - 0.5) * 2.2, 2.05 - v * (0.1 + 0.09 * math.sqrt(max(0, 1 - (2 * g - 1) ** 2))), 1.44 + 0.02 * v)
    p.sheet(valance, 32 if lod == 0 else 16, 1, "canvas", LINEN, dye=lambda i, j: (i // (4 if lod == 0 else 2)) % 2 == 0, flip=True)
    p.tube([(-1.12, 2.05, 1.42), (1.12, 2.05, 1.42)], 0.024, 5, tint=WOOD)
    for x in (-1.05, 1.05):
        p.tube([(x, -0.1, 1.44), (x, 2.08, 1.42)], 0.03, [6, 4][lod], tint=WOOD)


@piece(2, ground=False, reach=0.6)
def merlon(p, lod):
    """A merlon 1 × 1.1 × 0.6 m under a weathered coping, its foot at y = 0."""
    p.box((1.0, 0.98, 0.6), (0, 0.49, 0), layer="ashlar", bevel=0.03 if lod == 0 else 0)
    if lod == 0:
        p.box((1.06, 0.07, 0.66), (0, 1.0, 0), layer="plaster", tint=STONE, bevel=0.02)
        p.sheet(lambda u, v: ((u - 0.5) * 1.02, 1.03 + 0.1 * math.sin(math.pi * v), (0.5 - v) * 0.62), 1, 4, "plaster", STONE)
    else:
        p.box((1.04, 0.12, 0.64), (0, 1.04, 0), layer="plaster", tint=STONE, bevel=0)


@piece(2, ground=False, reach=0.6)
def merlon_basalt(p, lod):
    p.box((1.0, 0.98, 0.6), (0, 0.49, 0), layer="basalt", tint=(1.36, 1.3, 1.2), bevel=0.03 if lod == 0 else 0)
    p.box((1.06, 0.14, 0.66), (0, 1.03, 0), layer="basalt", tint=(1.5, 1.44, 1.34), bevel=0.03 if lod == 0 else 0)


# ---- fortification -------------------------------------------------------------------------
def hewn(p, size, at, layer="plaster", tint=STONE, bevel=0.03, wear=0.011):
    """A dressed block whose edges have been knocked about."""
    first = len(p.v)
    p.box(size, at, layer=layer, tint=tuple(t * p.u(0.92, 1.07) for t in tint), bevel=bevel)
    for k in range(first, len(p.v)):
        p.v[k] += Vector((p.u(-wear, wear), p.u(-wear, wear), p.u(-wear, wear)))


def moulding(p, profile, x0, x1, layer="plaster", tint=STONE, chamfer=0.0, caps=False):
    """A profile of (out, up) points drawn along x, facing +z, its ends eased."""
    n = len(profile)
    verts, faces, run = [], [], [0.0]
    for (z0, y0), (z1, y1) in zip(profile, profile[1:]):
        run.append(run[-1] + math.hypot(z1 - z0, y1 - y0))
    xs = [x0, x0 + chamfer, x1 - chamfer, x1] if chamfer else [x0, x1]
    for x in xs:
        ease = 0.75 if chamfer and x in (x0, x1) else 1.0
        verts += [(x, y, z * ease) for z, y in profile]
    ou = p.u(0, 5)
    for i in range(len(xs) - 1):
        for k in range(n - 1):
            a, b = i * n + k, (i + 1) * n + k
            faces.append(([a, b, b + 1, a + 1], [(xs[i] + ou, run[k]), (xs[i + 1] + ou, run[k]), (xs[i + 1] + ou, run[k + 1]), (xs[i] + ou, run[k + 1])]))
    if caps:
        for i, order in ((0, 1), (len(xs) - 1, -1)):
            idx = [i * n + k for k in range(n)][::-order]
            faces.append((idx, [(verts[j][2] + ou, verts[j][1]) for j in idx]))
    p.add(verts, faces, layer, tint)


def quoin(p, lod):
    """A corner stone, the wall's corner at the origin: it shows to +x and +z, long along x."""
    hewn(p, (0.68, 0.44, 0.36), (-0.32, 0.225, -0.16))


for i in range(3):
    def make(p, lod):
        quoin(p, lod)
    make.__name__ = f"quoin{i}"
    piece(1, ground=False, reach=0.3)(make)


@piece(1, ground=False, reach=0.4)
def string_slab(p, lod):
    """A length of string course, 1.2 m, its back on z = 0 and its top at y = 0."""
    t = tuple(c * p.u(0.95, 1.05) for c in STONE)
    moulding(p, [(0, -0.25), (0.04, -0.24), (0.075, -0.17), (0.14, -0.13), (0.155, -0.03), (0.13, 0.0), (0, 0.004)], -0.596, 0.596, tint=t, chamfer=0.02)


@piece(2, ground=False, reach=0.6)
def corbel(p, lod):
    """A two-stepped bracket under a parapet, 0.45 m out, its top at y = 0."""
    profile = [(0, -0.74), (0.1, -0.71), (0.2, -0.6), (0.225, -0.42), (0.3, -0.4), (0.4, -0.3), (0.45, -0.14), (0.45, 0.0)] if lod == 0 else [(0, -0.72), (0.24, -0.42), (0.45, -0.1), (0.45, 0.0)]
    moulding(p, profile, -0.14, 0.14, chamfer=0.015 if lod == 0 else 0.0, caps=True)


@piece(1, ground=False, reach=0.5)
def voussoir(p, lod):
    """A stone of an arch: 0.42 m along its curve, 0.5 m deep above it, 0.12 m before the wall."""
    first = len(p.v)
    hewn(p, (0.41, 0.5, 0.42), (0, 0.25, -0.09), bevel=0.028)
    for k in range(first, len(p.v)):
        p.v[k].x *= 0.94 + 0.12 * p.v[k].y / 0.5


@piece(2, ground=False, reach=0.8)
def brattice(p, lod):
    """A box machicolation over a gate, 2.6 m wide: three pairs of brackets, a wall to the breast
    and higher, open below. Its back lies on z = 0, its floor at y = 0."""
    fine = lod == 0
    for x in (-1.16, -0.4, 0.4, 1.16):
        for z, y, d in ((0.0, -0.62, 0.42), (0.0, -0.3, 0.78)):
            moulding(p, [(z, y - 0.3), (d * 0.55, y - 0.26), (d * 0.92, y - 0.1), (d, y), (d, y + 0.31), (0, y + 0.31)], x - 0.14, x + 0.14, chamfer=0.015 if fine else 0.0, caps=True)
    p.box((2.6, 1.7, 0.26), (0, 0.85, 0.74), layer="smallstone", bevel=0.02)
    for s in (-1, 1):
        p.box((0.26, 1.7, 0.62), (s * 1.17, 0.85, 0.31), layer="smallstone", bevel=0.02)
    # Splayed loops, the middle one longer.
    for x, h in ((-0.68, 0.7), (0.0, 0.95), (0.68, 0.7)):
        for s in (-1, 1):
            hewn(p, (0.15, h, 0.06), (x + s * 0.12, 0.88, 0.875), bevel=0.012 if fine else 0, wear=0.004)
        p.box((0.1, h, 0.02), (x, 0.88, 0.868), layer="roof", tint=(0.04, 0.035, 0.03), bevel=0)
    for x0 in (-1.33, -0.44, 0.45):
        moulding(p, [(0.86, 1.64), (0.94, 1.7), (0.94, 1.8), (0.74, 1.93), (0.52, 1.8), (0.52, 1.7)], x0, x0 + 0.87, chamfer=0.015 if fine else 0.0, caps=True)
    # A roof of slabs back to the wall.
    p.box((2.5, 0.12, 0.78), (0, 1.78, 0.32), Euler((0.16, 0, 0)), layer="roof", tint=STONE)


@piece(3, ground=False, reach=1.0)
def hoarding(p, lod):
    """A timber gallery hung outside a wall's top, 3 m long: beams through the wall, struts from
    below, a floor with gaps to drop stones through, a boarded breast with loops, wet hides against
    fire and a shingled lean-to roof. Its back lies on z = 0, its floor at y = 0."""
    q = min(lod, 1)
    A, B = (0.86, 0.77, 0.64), (0.7, 0.6, 0.49)
    for x in (-1.44, -0.48, 0.48, 1.44) if lod < 2 else (-1.4, 1.4):
        p.beam((x, -0.1, -0.35), (x, -0.1, 1.42), 0.15, tint=A)
        p.beam((x, -1.35, 0.0), (x, -0.16, 1.12), 0.12, tint=B)
        p.beam((x, -0.05, 1.27), (x, 2.05, 1.27), 0.13, tint=A)
        p.beam((x, 2.78, -0.42), (x, 1.93, 1.62), 0.1, tint=B)
    p.beam((-1.5, -1.35, 0.05), (1.5, -1.35, 0.05), 0.13, tint=B)
    p.beam((-1.5, 2.08, 1.27), (1.5, 2.08, 1.27), 0.13, tint=A)
    # Boards, the breast of them in two heights round the loops.
    for k in range(5 if q == 0 else 1):
        w = 0.2 if q == 0 else 1.2
        p.box((3.0, 0.045, w), (0, 0.0, 0.18 + k * 0.235 if q == 0 else 0.68), layer="planks", tint=(p.u(0.8, 1.0), p.u(0.75, 0.92), 0.78), bevel=0.006 if q == 0 else 0)
    n = 15 if q == 0 else 3
    for k in range(n):
        w = 3.0 / n
        x = -1.5 + (k + 0.5) * w
        t = p.u(0.82, 1.08)
        tint = (t, t * 0.94, t * 0.86)
        if q == 0 and k % 5 == 2:
            p.box((w - 0.012, 0.95, 0.04), (x, 0.47, 1.355), layer="planks", tint=tint, bevel=0.006)
            p.box((w - 0.012, 0.42, 0.04), (x, 1.81, 1.355), layer="planks", tint=tint, bevel=0.006)
        else:
            y = p.u(-0.05, 0.03) if q == 0 else 0
            p.box((w - 0.012, 2.05, 0.04), (x, 1.0 + y, 1.355), layer="planks", tint=tint, bevel=0.006 if q == 0 else 0)
    for x, w in ((-0.95, 0.7), (0.55, 0.85)) if lod < 2 else ():
        f = lambda u, v, x=x, w=w: (x + (u - 0.5) * w * (1 - 0.12 * math.sin(v * 5)), 1.0 - (0.9 + 0.12 * math.sin(u * 7)) * v, 1.40 + 0.02 * math.sin(u * 9 + v * 4))
        p.sheet(f, 6 if q == 0 else 2, 5 if q == 0 else 2, "bark", (0.62, 0.44, 0.32), flip=True)
    rows = 6 if q == 0 else 1
    for k in range(rows):
        a, b = k / rows, (k + 1.25) / rows if q == 0 else 1
        z0, z1 = -0.5 + 2.2 * a, -0.5 + 2.2 * b
        y0, y1 = 2.9 - 0.93 * a + 0.03, 2.9 - 0.93 * b + 0.05
        m = 10 if q == 0 else 1
        for i in range(m):
            w = 3.06 / m
            x = -1.53 + (i + 0.5) * w
            j = p.u(-0.02, 0.02) if q == 0 else 0
            t = p.u(0.7, 1.0)
            d = Vector((0, y1 - y0 + j * 0.3, z1 - z0))
            c = Vector((x, (y0 + y1) / 2, (z0 + z1) / 2 + j))
            p.beam(c - d / 2, c + d / 2, w - 0.012, 0.03, layer="planks", tint=(t, t * 0.95, t * 0.9), bevel=0.005 if q == 0 else 0)


@piece(2, ground=False, reach=0.8)
def portcullis(p, lod):
    """The foot of a raised portcullis, 7 × 2.4 m, its iron points at y = 0."""
    for k in range(18):
        x = -3.4 + k * 0.4
        p.beam((x, 0.12, 0), (x, 2.4, 0), 0.13, 0.1, tint=(0.62, 0.54, 0.45), bevel=0.012 if lod == 0 else 0)
        if lod == 0:
            p.tube([(x, 0.3, 0), (x, 0.14, 0), (x, 0.0, 0)], [0.085, 0.075, 0.004], 4, "iron", (0.9, 0.85, 0.8), caps=False)
    for y in (0.55, 1.15, 1.75, 2.3):
        for z in (-0.08, 0.08):
            p.beam((-3.5, y, z), (3.5, y, z), 0.11, 0.06, tint=(0.7, 0.6, 0.5), bevel=0.01 if lod == 0 else 0)
        for k in range(18 if lod == 0 else 0):
            lathe_ball(p, (-3.4 + k * 0.4, y, 0.115), 0.028, tint=(1, 0.95, 0.9), sides=5)


@piece(2, ground=False, reach=0.4)
def finial(p, lod):
    """The gilt spindle on a dome."""
    p.lathe([(0.1, 0.0), (0.05, 0.12), (0.12, 0.22), (0.05, 0.33), (0.085, 0.42), (0.03, 0.5), (0.004, 0.85)], [10, 6][lod], "iron", BRASS)


@piece(2, reach=0.8)
def roof_goods(p, lod):
    """What lives on a flat roof: jars, a mat, a low bed of drying straw."""
    jar(p, lod, (0, 0, 0), 0.7)
    jar(p, lod, (0.32, 0, 0.1), 0.55, (1.15, 1.05, 0.95))
    p.box((1.0, 0.03, 1.5), (1.1, 0.03, 0.3), layer="straw", tint=(0.9, 0.84, 0.74))
    p.lathe([(0.24, 0), (0.28, 0.14), (0.26, 0.14), (0.22, 0.04), (0.01, 0.04)], [12, 7][lod], "straw", HEMP, (0.25, 0, 0.6))


# ---- trees ------------------------------------------------------------------------------
def limb(p, lod, a, d, length, r0, r1, bend, sides, layer="bark", tint=(1, 1, 1), n=5, rough=0.12):
    a, d = Vector(a), Vector(d).normalized()
    pts, q = [a.copy()], a.copy()
    for i in range(n):
        d = (d + Vector((p.u(-1, 1), p.u(-0.4, 0.8), p.u(-1, 1))) * bend).normalized()
        q = q + d * length / n
        pts.append(q.copy())
    p.tube(pts, [r0 + (r1 - r0) * (i / n) ** 0.8 for i in range(n + 1)], sides, layer, tint, caps=False, rough=rough if lod == 0 else 0)
    return pts, d


def broadleaf(p, lod, height, spread, trunk_h, trunks, r, cells, cards, size, tint, flat=1.0, bark=(1, 1, 1), clumps=9):
    """A tree of leaning trunks forking into boughs, leaf cards massed round their ends."""
    ends = []
    sides = [9, 6, 4][lod]
    for t in range(trunks):
        a = TAU * (t + p.u(-0.2, 0.2)) / trunks + 0.7
        lean = 0.12 if trunks == 1 else 0.5
        pts, d = limb(p, lod, (math.sin(a) * r * 0.5 * (trunks > 1), -0.15, math.cos(a) * r * 0.5 * (trunks > 1)), (math.sin(a) * lean, 1, math.cos(a) * lean), trunk_h, r * (1.25 if trunks == 1 else 0.85), r * 0.6, 0.16, sides, tint=bark, n=[6, 3, 2][lod])
        forks = max(2, clumps // trunks)
        for f in range(forks):
            # Boughs of a leaning trunk stay on its own side.
            b = a + (f - (forks - 1) / 2) * (TAU / clumps * 1.15) + p.u(-0.2, 0.2) if trunks > 1 else TAU * (f + p.u(-0.3, 0.3)) / forks + a
            out = p.u(0.55, 1.0)
            tip = Vector((math.sin(b) * spread * 0.62 * out, trunk_h + (height - trunk_h) * p.u(0.25, 0.72) * (1.25 - 0.45 * out), math.cos(b) * spread * 0.62 * out))
            start = pts[-1] if f % 2 else pts[-2]
            v = tip - start
            if lod < 2:
                # Out along the trunk's own line first, then away toward the light.
                knee = start + d * v.length * 0.34 + v * 0.18 + Vector((p.u(-1, 1), 0, p.u(-1, 1))) * v.length * 0.05
                n = [6, 3][lod]
                q = [start * (1 - t) ** 2 + knee * 2 * t * (1 - t) + tip * t * t for t in (i / n for i in range(n + 1))]
                p.tube(q, [r * (0.5 - 0.42 * (i / n) ** 0.7) for i in range(n + 1)], [6, 4][lod], "bark", bark, caps=False, rough=0.08 if lod == 0 else 0)
                ends.append(q[-1])
            else:
                ends.append(tip)
    mid = Vector((0, trunk_h + (height - trunk_h) * 0.45, 0))
    n = cards[lod]
    s = size * [1, 1.45, 2.25][lod]
    R = spread * 0.62
    for k in range(n):
        e = ends[k % len(ends)]
        o = Vector(p.rng.normal(size=3))
        o.normalize()
        o *= spread * 0.24 * p.u(0.3, 1.0) ** 0.5
        o.y *= flat
        c = e + o
        d = (c - mid)
        d = Vector((d.x, d.y * 0.6 + spread * 0.12, d.z)).normalized()
        up = (d + Vector(p.rng.normal(size=3)) * 0.45 + Vector((0, 0.35, 0))).normalized()
        cell = cells[k % len(cells)]
        g = p.u(0.9, 1.12)
        foot = c - up * s * 0.45
        p.card(foot, up, s * p.u(0.8, 1.15), cell, None, (tuple(mid - Vector((0, height * 0.12, 0))), R * 1.05), 0.2, (tint[0] * g, tint[1] * g, tint[2] * g), 1.0, [2, 1, 1][lod])


TREE = dict(ground=False, reach=1.2, smooth=70)


@piece(3, **TREE)
def olive0(p, lod):
    broadleaf(p, lod, 4.3, 3.0, 1.15, 2, 0.24, [(0, 0), (1, 0)], (150, 56, 18), 0.95, (0.98, 0.97, 0.9), 0.8, (1.5, 1.42, 1.3), 12)


@piece(3, **TREE)
def olive1(p, lod):
    broadleaf(p, lod, 3.9, 2.8, 0.9, 3, 0.2, [(1, 0), (0, 0)], (140, 52, 17), 0.9, (0.94, 0.94, 0.88), 0.8, (1.4, 1.34, 1.24), 12)


@piece(3, **TREE)
def oak0(p, lod):
    broadleaf(p, lod, 6.9, 4.6, 1.7, 1, 0.3, [(0, 1), (1, 1)], (190, 66, 22), 1.25, (1.16, 1.12, 1.0), 0.85, (1.25, 1.18, 1.05), 15)


@piece(3, **TREE)
def oak1(p, lod):
    broadleaf(p, lod, 6.0, 4.9, 1.2, 2, 0.25, [(1, 1), (0, 1)], (180, 64, 22), 1.2, (1.2, 1.1, 0.94), 0.75, (1.2, 1.12, 1.0), 14)


@piece(3, **TREE)
def acacia(p, lod):
    """An umbrella thorn: bare forking boughs under a thin flat crown."""
    ends = []
    pts, d = limb(p, lod, (0, -0.15, 0), (0.15, 1, 0.05), 1.7, 0.2, 0.13, 0.14, [9, 6, 4][lod], tint=(1.3, 1.15, 0.95), n=[5, 3, 2][lod])
    for k in range(8):
        a = TAU * k / 8 + p.u(-0.2, 0.2)
        out = p.u(1.1, 2.5) if k % 2 else p.u(0.4, 1.3)
        tip = Vector((math.sin(a) * out, 4.1 - out * 0.13 + p.u(-0.15, 0.2), math.cos(a) * out))
        v = tip - pts[-1]
        if lod < 2:
            limb(p, lod, pts[-1], v + Vector((0, -0.2, 0)), v.length, 0.085, 0.02, 0.1, [5, 4][lod], tint=(1.3, 1.15, 0.95), n=[4, 2][lod], rough=0.04)
        ends.append(tip)
    n = (170, 70, 20)[lod]
    s = [0.78, 1.12, 2.0][lod]
    for k in range(n):
        a, q = p.u(0, TAU), 2.9 * math.sqrt(p.u(0.0, 1))
        c = Vector((math.sin(a) * q, 4.25 - q * 0.15 + p.u(-0.22, 0.14), math.cos(a) * q))
        up = Vector((math.sin(a) * 0.8 + p.u(-0.6, 0.6), p.u(0.1, 0.5), math.cos(a) * 0.8 + p.u(-0.6, 0.6)))
        g = p.u(0.9, 1.12)
        p.card(c - up.normalized() * s * 0.5, up, s * p.u(0.8, 1.1), (3, 0), (0, 1, 0.3) if k % 3 else None, ((0, 2.6, 0), 2.4), 0.12, (0.98 * g, 0.98 * g, 0.9 * g), 1.0, 1)


@piece(3, **TREE)
def cypress(p, lod):
    limb(p, lod, (0, -0.15, 0), (0, 1, 0), 2.2, 0.16, 0.1, 0.03, [7, 5, 4][lod], tint=(1.1, 1.0, 0.9), n=3)
    H = 8.6
    n = (110, 42, 14)[lod]
    s = [1.35, 2.0, 3.4][lod]
    for k in range(n):
        t = (k + 0.5) / n
        y = 0.35 + (H - 1.5) * t
        r = 0.72 * math.sin(math.pi * min(1, 0.22 + t * 0.8)) ** 0.75 * (1.05 - t * 0.45)
        a = k * 2.4
        o = Vector((math.sin(a), 0, math.cos(a)))
        up = Vector((o.x * 0.14, 1, o.z * 0.14))
        g = p.u(0.88, 1.12)
        p.card(Vector((o.x * r * 0.62, y - s * 0.3, o.z * r * 0.62)), up, s * p.u(0.85, 1.1) * (1.1 - 0.35 * t), (2, 0), o + Vector((p.u(-0.5, 0.5), 0, p.u(-0.5, 0.5))), ((0, y, 0), 0.85), 0.06, (1.05 * g, 1.05 * g, 1.0 * g), 0.5, 1, aspect=1.0)


def date_palm(p, lod, height, lean):
    sides = [10, 6, 5][lod]
    n = [16, 6, 3][lod]
    pts = [(lean * (k / n) ** 2, height * k / n - 0.1, lean * 0.4 * (k / n) ** 1.5) for k in range(n + 1)]
    # Old leaf bases ring the stem.
    rad = [(0.2 + 0.1 * (1 - k / n) ** 4) * (1.12 if k % 2 and lod == 0 else 1.0) for k in range(n + 1)]
    p.tube(pts, rad, sides, "palmbark", (1.15, 1.08, 1.0), caps=False, rough=0.08 if lod == 0 else 0)
    top = Vector(pts[-1])
    if lod == 0:
        p.lathe([(0.2, -0.25), (0.3, 0.05), (0.24, 0.3), (0.05, 0.5)], 9, "palmbark", (0.95, 0.85, 0.7), top)
    fronds = [46, 30, 18][lod]
    for k in range(fronds):
        t = k / fronds
        a = k * 2.39996
        dead = lod < 2 and k >= fronds - [6, 4, 0][lod]
        rise = 1.15 - 1.5 * t if not dead else -1.0
        L = p.u(2.5, 3.0) * (0.82 + 0.3 * math.sin(math.pi * min(1, t + 0.25)))
        segs = [6, 4, 3][lod]
        d = Vector((math.sin(a) * math.cos(rise), math.sin(rise), math.cos(a) * math.cos(rise)))
        q = top + Vector((0, 0.2, 0))
        mid = [q]
        for _ in range(segs):
            d = (d + Vector((0, -[0.95, 1.4, 1.8][lod] / segs * (0.7 if not dead else 0.3), 0))).normalized()
            q = q + d * L / segs
            mid.append(q)
        side = Vector((math.cos(a), 0, -math.sin(a)))
        w = 0.62
        c0 = 2 if dead else 0
        g = p.u(0.88, 1.12)
        tint = (0.95 * g, 0.86 * g, 0.7 * g) if dead else (0.66 * g, 0.84 * g, 0.62 * g)
        for s in (-1, 1):
            # Each half droops from the rib: a V in section.
            base = len(p.v)
            for m in mid:
                p.v.append(m.copy())
                p.v.append(m + side * s * w * 0.86 + Vector((0, 0.10 if not dead else -0.35, 0)))
            for j in range(segs):
                idx = [base + 2 * j, base + 2 * j + 1, base + 2 * j + 3, base + 2 * j + 2]
                u0, u1 = (c0 + 2 * (0.01 + 0.98 * j / segs)) / 4, (c0 + 2 * (0.01 + 0.98 * (j + 1) / segs)) / 4
                vm, ve = 2.5 / 4, (2.5 + s * 0.24) / 4
                sw = [0.7 * j / segs, 0.9 * j / segs, 0.9 * (j + 1) / segs, 0.7 * (j + 1) / segs]
                p.card_faces.append((idx, [(u0, vm), (u0, ve), (u1, ve), (u1, vm)], tint, sw, (tuple(top - Vector((0, 1.6, 0))), 2.2)))


@piece(3, **TREE)
def palm0(p, lod):
    date_palm(p, lod, 6.6, 0.7)


@piece(3, **TREE)
def palm1(p, lod):
    date_palm(p, lod, 5.2, -0.45)


def bush(p, lod, cells, n, r, h, tint, size):
    s = size * [1, 1.35, 1.7][lod]
    for k in range(n[lod]):
        a = k * 2.4 + p.u(-0.3, 0.3)
        q = r * math.sqrt((k + 0.3) / n[lod]) * 0.62
        up = Vector((math.sin(a) * q * 1.3, 0.62 + p.u(0, 0.35), math.cos(a) * q * 1.3))
        g = p.u(0.88, 1.14)
        face = Vector((math.sin(a + 0.6), 0.25, math.cos(a + 0.6)))
        p.card((math.sin(a) * q * 0.7, -0.06, math.cos(a) * q * 0.7), up, h * s * p.u(0.8, 1.15), cells[k % len(cells)], face, ((0, -0.15 * h, 0), r * 0.95), 0.22, (tint[0] * g, tint[1] * g, tint[2] * g), 0.5, [2, 1, 1][lod], aspect=1.15)


@piece(3, ground=False)
def scrub0(p, lod):
    """Thorny burnet: a low, dense, half-dead cushion."""
    bush(p, lod, [(2, 1), (2, 1), (3, 1)], (13, 7, 4), 0.85, 0.75, (1.12, 1.06, 0.98), 1.0)


@piece(3, ground=False)
def scrub1(p, lod):
    bush(p, lod, [(3, 1), (2, 1)], (11, 6, 4), 0.8, 0.85, (1.16, 1.06, 0.95), 1.0)


@piece(3, ground=False)
def scrub2(p, lod):
    """Lentisk: greener, taller."""
    bush(p, lod, [(0, 1), (2, 1), (1, 1)], (14, 7, 4), 0.85, 0.95, (1.02, 1.0, 0.92), 1.0)


@piece(2, ground=False)
def thistle(p, lod):
    for k in range([5, 2][lod]):
        a = k * 2.2
        q = 0.0 if k == 0 else 0.26
        p.card((math.sin(a) * q, -0.03, math.cos(a) * q), (math.sin(a) * 0.15, 1, math.cos(a) * 0.15), p.u(0.7, 1.0), (3, 3), (math.sin(a * 1.7), 0, math.cos(a * 1.7)), None, 0.08, (1.1, 1.05, 0.95), 0.8, 1)


# ---- grass cards, scattered by the client -------------------------------------------------
def tuft(p, cell, n, h, w):
    for k in range(n):
        a = math.pi * k / n + 0.3
        p.card((0, -0.02, 0), (0.06 * math.sin(a), 1, 0.06 * math.cos(a)), h, cell, (math.sin(a), 0, math.cos(a)), None, 0.1, (1.12, 1.08, 1.0), 1.0, 1, aspect=w)


@piece(1, ground=False)
def grass_dry(p, lod):
    tuft(p, (0, 3), 3, 0.62, 1.0)


@piece(1, ground=False)
def grass_green(p, lod):
    tuft(p, (1, 3), 3, 0.62, 1.15)


@piece(1, ground=False)
def wheat(p, lod):
    tuft(p, (2, 3), 2, 1.0, 0.95)


@piece(1, ground=False, reach=0.5, smooth=30)
def pebble(p, lod):
    """A stone for the carpet underfoot: two dozen triangles, unit size."""
    verts, faces, n = [(0, 0.78, 0.06)], [], 6
    for y, r in ((0.52, 0.72), (-0.1, 1.0)):
        for k in range(n):
            a = TAU * k / n + y
            q = r * p.u(0.72, 1.1)
            verts.append((math.sin(a) * q, y + p.u(-0.12, 0.12), math.cos(a) * q * 0.8))
    uv = lambda f: [(verts[i][0], verts[i][2] + verts[i][1]) for i in f]
    for k in range(n):
        k1 = (k + 1) % n
        for f in ([0, 1 + k, 1 + k1], [1 + k, 1 + n + k, 1 + n + k1, 1 + k1]):
            faces.append((f, uv(f)))
    p.add(verts, faces, "rock", (1.0, 0.97, 0.92))


# ---- photoscanned boulders ----------------------------------------------------------------
def scan(name):
    """A Poly Haven boulder: its texture's colour variation goes to the vertices, its surface
    to the kit's own rock texture, box-mapped."""
    def make(p, lod):
        before = set(bpy.data.objects)
        bpy.ops.import_scene.gltf(filepath=str(CACHE / name / "model.gltf"))
        obs = [o for o in bpy.data.objects if o not in before]
        meshes = [o for o in obs if o.type == "MESH"]
        ob = max(meshes, key=lambda o: len(o.data.polygons))
        me = ob.data
        img = next((i for i in bpy.data.images if name in (i.filepath + i.name) and "diff" in (i.filepath + i.name)), None)
        target = [1000, 260, 70][lod]
        mod = ob.modifiers.new("d", "DECIMATE")
        tris = sum(len(q.vertices) - 2 for q in me.polygons)
        mod.ratio = target / tris
        dg = bpy.context.evaluated_depsgraph_get()
        ev = ob.evaluated_get(dg)
        low = ev.to_mesh()
        world = ob.matrix_world
        co = np.array([tuple(world @ v.co) for v in low.vertices])
        co = np.stack([co[:, 0], co[:, 2], -co[:, 1]], 1)
        lo, hi = co.min(0), co.max(0)
        c = (lo + hi) / 2
        size = max(hi[0] - lo[0], hi[2] - lo[2]) / 2
        co = (co - [c[0], lo[1], c[2]]) / size
        uvl = low.uv_layers.active.data
        W, H = img.size
        px = np.empty(W * H * 4, np.float32)
        img.pixels.foreach_get(px)
        px = px.reshape(H, W, 4)[..., :3]
        # A quarter-size mean is enough for vertex colour.
        k = 16
        small = px[: H // k * k, : W // k * k].reshape(H // k, k, W // k, k, 3).mean((1, 3))
        opaque = small[small.sum(2) > 0.05]
        mean = opaque.mean(0)
        faces = []
        low.calc_loop_triangles()
        for t in low.loop_triangles:
            idx = list(t.vertices)
            a, b, d = (co[i] for i in idx)
            n = np.cross(b - a, d - a)
            ax = int(np.argmax(np.abs(n)))
            uv = [(co[i][2], co[i][1]) if ax == 0 else (co[i][0], co[i][2]) if ax == 1 else (co[i][0], co[i][1]) for i in idx]
            s = np.mean([small[int(np.clip(uvl[l].uv[1] % 1 * small.shape[0], 0, small.shape[0] - 1)), int(np.clip(uvl[l].uv[0] % 1 * small.shape[1], 0, small.shape[1] - 1))] for l in t.loops], 0)
            v = float(np.clip((s / mean).mean(), 0.55, 1.45))
            faces.append((idx, uv, v))
        verts = [tuple(q) for q in co]
        base = len(p.v)
        p.v += [Vector(q) for q in verts]
        # Average the tint at vertices so neighbouring faces blend.
        acc = np.zeros((len(verts), 2))
        for idx, _, v in faces:
            for i in idx:
                acc[i] += (v, 1)
        tone = acc[:, 0] / np.maximum(acc[:, 1], 1)
        for idx, uv, _ in faces:
            t = float(np.mean([tone[i] for i in idx]))
            t = round(0.72 + 0.36 * t, 2)
            p.f.append(([base + i for i in idx], uv, LAYER["rock"], (t, t * 0.985, t * 0.96)))
        ev.to_mesh_clear()
        for o in obs:
            bpy.data.objects.remove(o, do_unlink=True)
    return make


for i, name in enumerate(("namaqualand_boulder_03", "namaqualand_boulder_04", "namaqualand_boulder_05", "namaqualand_boulder_06", "stone_01")):
    fn = scan(name)
    fn.__name__ = f"boulder{i}"
    piece(3, reach=0.8, smooth=58)(fn)


# -------------------------------------------------------------------------------------------
if __name__ == "__main__":
    t0 = time.time()
    glb = Glb()
    for name, (fn, levels, opts) in PIECES.items():
        if ONLY and name not in ONLY:
            continue
        for lod in range(levels):
            p = Piece(sum(map(ord, name)) * 7)
            fn(p, lod)
            glb.add(f"{name}.{lod}", bake(p, **opts))
        print(f"{name:16}", [glb.tris[f"{name}.{k}"] for k in range(levels)])
    out = RAW
    if not ONLY:
        glb.write(out)
        print("wrote", out, f"{out.stat().st_size / 1e6:.2f} MB in {time.time() - t0:.0f} s")
