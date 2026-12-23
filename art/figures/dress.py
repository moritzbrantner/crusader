"""Clothes, armour, helmets and arms, cut to the body and skinned to its skeleton."""

import math

import numpy as np

import drape
from kit import (TAU, Piece, Surface, ball, box, ease, grid, lathe, merge, orient, ring, srgb,
                 subdivide, thicken, tube)
from textures import TILES

UP = np.array([0.0, 1.0, 0.0])
IRON = srgb(0xD8DADC)
DARK_IRON = srgb(0x9A9894)
BRASS = srgb(0xE0B262)
GOLD = srgb(0xF2C25E)
LINEN = srgb(0xE9DEC6)
BLACK = srgb(0x0B0A0A)
BROWN = srgb(0x7A5232)
DARK_BROWN = srgb(0x4A3020)
TAN = srgb(0xA47A4C)


def cylinder_uv(p, axis=UP, centre=(0, 0, 0), turns=None):
    """Lays a tiling material round an axis, one texel size, a whole number of repeats round."""
    tile = TILES.get(p.mat, 0.2)
    a = np.asarray(axis, float) / np.linalg.norm(axis)
    side = np.cross(a, (0, 0, 1.0))
    side /= np.linalg.norm(side)
    other = np.cross(a, side)
    q = p.v - centre
    r = np.linalg.norm(q - np.outer(q @ a, a), axis=1)
    turn = max(1, round(float(np.median(r)) * TAU / tile)) * tile

    def fn(x):
        x = x - centre
        return np.c_[np.arctan2(x @ side, x @ other) / TAU * turn, x @ a]

    fn.turn = turn
    return p.project_uv(fn)


def flat_uv(p):
    """Each face laid flat along its own plane: for small hard things."""
    out = []
    for f in p.f:
        q = p.v[f]
        n = np.abs(np.cross(q[1] - q[0], q[2] - q[0]))
        out.append(np.delete(q, int(n.argmax()), axis=1))
    p.uv = out
    return p


class Tailor:
    def __init__(self, body):
        self.b = b = body
        faces = lambda g: [b.faces[i] for i in b.groups[g]]
        self.skin = Piece(b.v, faces("body"), b.w,
                          [np.array([b.uvs[k] for k in b.face_uvs[i]]) for i in b.groups["body"]],
                          mat="skin")
        self.suit = Piece(b.v, faces("helper-tights"), b.w, mat="cloth").keep(range(len(b.groups["helper-tights"])))
        self.eyes = [Piece(b.v, faces(f"helper-{s}-eye"), b.w,
                           [np.array([b.uvs[k] for k in b.face_uvs[i]]) for i in b.groups[f"helper-{s}-eye"]],
                           mat="eye").keep(range(len(b.groups[f"helper-{s}-eye"]))) for s in "rl"]
        s = self.suit
        self.arm = sum(s.w[:, b.index[f"{j}.{k}"]] for j in ("shoulder", "upperarm", "forearm", "wrist", "hand")
                       for k in "rl")
        self.dressed = Surface(s.v, s.f, s.w)
        head = [f for f in self.skin.f if b.v[f].mean(0)[1] > 1.36 and abs(b.v[f].mean(0)[0]) < 0.2]
        both_v = np.r_[b.v, s.v]
        both_f = head + [[i + len(b.v) for i in f] for f in s.f]
        self.bust = Surface(both_v, both_f, np.r_[b.w, s.w])
        self.centre = np.array([0, 1.62, -0.045])
        self.under = self.dressed
        self.worn = []  # the fallen garments so far

    # --- measuring ---

    def along_arm(self, x):
        """0 at the shoulder, 1 at the elbow, 2 at the wrist."""
        m = self.b.landmarks
        x = np.atleast_2d(x)
        x = np.c_[np.abs(x[:, 0]), x[:, 1:]]
        a, e, h = (m[f"r-{k}"] for k in ("shoulder", "elbow", "hand"))
        t1 = (x - a) @ (e - a) / ((e - a) @ (e - a))
        t2 = (x - e) @ (h - e) / ((h - e) @ (h - e))
        return np.where(t1 < 1, t1, 1 + np.maximum(t2, 0))

    def limb_uv(self, p, limit=0.5):
        """Arms round their own axis, everything else round the body."""
        m = self.b.landmarks
        out = [None] * len(p.f)
        groups = {}
        for i, f in enumerate(p.f):
            c = p.v[f].mean(0)
            w = p.w[f].mean(0)
            side = "r" if c[0] > 0 else "l"
            arm = sum(w[self.b.index[f"{j}.{side}"]] for j in ("shoulder", "upperarm", "forearm", "wrist", "hand"))
            leg = sum(w[self.b.index[f"{j}.{side}"]] for j in ("thigh", "shin", "foot", "toe"))
            kind = ("arm" if self.along_arm(c)[0] < 1 else "forearm") if arm > limit else "leg" if leg > 0.6 and c[1] < 0.88 else "trunk"
            groups.setdefault((kind, side if kind != "trunk" else ""), []).append(i)
        for (kind, side), idx in groups.items():
            q = p.keep(idx)
            if "arm" in kind:
                a, h = (m[f"{side}-{k}"] for k in (("shoulder", "elbow") if kind == "arm" else ("elbow", "hand")))
                cylinder_uv(q, h - a, a)
            elif kind == "leg":
                a, h = m[f"{side}-upper-leg"], m[f"{side}-ankle"]
                cylinder_uv(q, a - h, a)
            else:
                cylinder_uv(q)
            for k, i in enumerate(idx):
                out[i] = q.uv[k]
        p.uv = out
        return p

    def around(self, y, n, gap=0.0, surface=None, centre=(0, 0), power=None, far=0.6):
        """A ring of points at height y just outside the clothes so far."""
        s = surface or self.under
        out = []
        for a in np.arange(n) / n * TAU:
            d = np.array([math.sin(a), 0, -math.cos(a)])
            r = s.ray((centre[0], y, centre[1]), d, far) or 0.1
            out.append(r + gap)
        r = np.array(out)
        # A taut strap spans the hollows.
        for _ in range(3):
            r = np.maximum(r, (np.roll(r, 1) + np.roll(r, -1)) / 2)
        a = np.arange(n) / n * TAU
        return np.c_[np.sin(a) * r + centre[0], np.full(n, y), -np.cos(a) * r + centre[1]]

    def wear(self, *pieces):
        """What is put on next goes over these."""
        v, f, w, n = [self.under.v], list(self.under.f), [self.under.w], len(self.under.v)
        for p in pieces:
            v.append(p.v)
            f += [[i + n for i in x] for x in p.f]
            w.append(p.w)
            n += len(p.v)
        self.under = Surface(np.concatenate(v), f, np.concatenate(w))

    def skirt_weights(self, p, top=0.99, loose=1.0, split=()):
        """Hangs a skirt from the hips: over the swinging joints by azimuth and height. Cloth on
        one side of a slit does not follow the other's."""
        from body import SKIRT_AZIMUTH, SKIRT_NODES, SKIRTS

        b = self.b
        w = np.zeros((len(p.v), len(b.names)))
        az = np.degrees(np.arctan2(p.v[:, 0], -p.v[:, 2])) % 360
        y = p.v[:, 1]
        down = ease((top - y) / 0.13) * loose
        # The share of each joint of a chain, going over from one to the next about its node.
        level = [ease((SKIRT_NODES[k] + 0.05 - y) / 0.1) for k in (1, 2)]
        share = [1 - level[0], level[0] * (1 - level[1]), level[0] * level[1]]
        step = 360 / len(SKIRTS)
        x = (az - SKIRT_AZIMUTH[SKIRTS[0]]) / step
        k0 = np.floor(x).astype(int)
        t = ease(x - k0)
        for s in split:
            # Which side of the slit, surely so below where it opens.
            near = np.abs((az - s + 180) % 360 - 180) < step / 2
            side = (((az - s + 180) % 360 - 180) > 0).astype(float)
            open_ = ease((top - 0.12 - y) / 0.1)
            t = np.where(near, t + (side - t) * open_, t)
        for i in range(len(p.v)):
            for c, much in ((k0[i], 1 - t[i]), (k0[i] + 1, t[i])):
                for k in range(3):
                    w[i, b.index[f"skirt{k + 1}.{SKIRTS[c % len(SKIRTS)]}"]] += much * share[k][i] * down[i]
            w[i, b.index["pelvis"]] += 1 - down[i]
        up = y > top
        if up.any():
            w[up] = self.dressed.weights(p.v[up])
        p.w = w
        return p

    # --- cloth that falls ---

    def hang(self, name, p, over, seams, cloth="wool", gap=0.005):
        """Lets a piece fall on the body, `over` metres of clothes between them. `seams` says which
        edges are drawn in and how close: `neck` the highest, `waist` the lowest, `cuff` those at
        the sides; `top` holds a skirt by its upper edge where it is."""
        from mathutils import Vector
        from mathutils.bvhtree import BVHTree

        v, f = body = drape.solid(self.suit, over)
        tree = BVHTree.FromPolygons([Vector(x) for x in v], [list(map(int, x)) for x in f])
        # No cloth begins inside him.
        for i, x in enumerate(p.v):
            at, normal, _, _ = tree.find_nearest(Vector(x))
            short = 0.005 - (Vector(x) - at).dot(normal)
            if short > 0:
                p.v[i] = np.array(Vector(x) + normal * short)
        pins, goal = [], []
        if "neck_ring" in seams:
            # The inner edge, drawn down onto the neck.
            ring_ = min(drape.loops(p), key=lambda r: np.hypot(p.v[r, 0], p.v[r, 2]).mean())
            for i in ring_:
                at = p.v[i] - (0, 0.03, 0)
                near, normal, _, _ = tree.find_nearest(Vector(at))
                deep = (Vector(at) - near).dot(normal)
                pins.append(i)
                goal.append(np.array(near + normal * seams["neck_ring"]) if deep < seams["neck_ring"] else at)
        elif "collar" in seams:
            # The upper edge, gathered round the neck.
            high = p.v[:, 1].max()
            for i in np.flatnonzero(p.v[:, 1] > high - 0.004):
                x = p.v[i] - (0, 0, -0.03)
                a = np.arctan2(x[0], x[2]) * 0.92
                pins.append(i)
                g = Vector((np.sin(a) * seams["collar"], 1.49, -0.03 + np.cos(a) * seams["collar"]))
                near, normal, _, _ = tree.find_nearest(g)
                goal.append(np.array(near + normal * 0.008 if (g - near).dot(normal) < 0.008 else g))
        elif "top" in seams:
            high = p.v[:, 1].max()
            pins = list(np.flatnonzero(p.v[:, 1] > high - seams["top"]))
            goal = list(p.v[pins])
        else:
            rings = drape.loops(p)
            middle = sorted((r for r in rings if abs(p.v[r, 0].mean()) < 0.05), key=lambda r: p.v[r, 1].mean())
            named = [("neck", middle[-1]), ("waist", middle[0])] + [("cuff", r) for r in rings if abs(p.v[r, 0].mean()) >= 0.05]
            for kind, ring in named:
                if kind not in seams:
                    continue
                for i in ring:
                    at, normal, _, _ = tree.find_nearest(Vector(p.v[i]))
                    g = np.array(at + normal * seams[kind])
                    if kind == "waist":
                        # Tucked up under the belt, so that it blouses over it.
                        g[1] = p.v[i][1] + 0.014
                    pins.append(i)
                    goal.append(g)
        drape.fall(name, p, body, pins, np.array(goal), cloth)
        if self.worn:
            # Each fell on the body alone: what lies outside goes over what lies inside.
            v, f, n = [], [], 0
            for q in self.worn:
                v.append(q.v)
                f += [[i + n for i in x] for x in q.f]
                n += len(q.v)
            Surface(np.concatenate(v), f, np.concatenate([q.w for q in self.worn])).clear(p, gap)
        return p

    def garment(self, name, mat, color=(1, 1, 1), ease_=0.042, sleeve=1.9, low=0.99, over=0.006, cloth="wool", smooth=8, collar=1.47, cuff=0.012, neck=0.008):
        """A roomy top, fallen from the shoulders and girt at the waist."""
        p = self.shirt(mat, ease_, color, sleeve=sleeve, low=low, smooth=smooth, collar=collar, levels=1, drawn=False)
        drape.even(p, 5)
        seams = {"neck": neck, "waist": 0.012}
        if sleeve > 1:
            seams["cuff"] = cuff
        self.hang(name, p, over, seams, cloth)
        p.sharp = 180
        self.worn.append(p)
        return p

    # --- skin ---

    def face(self, low=1.37, color=(1, 1, 1)):
        """Head and neck, without what no one sees inside the mouth."""
        b = self.b
        hd = b.index["head"]
        keep = []
        for i, f in enumerate(self.skin.f):
            c = b.v[f].mean(0)
            inside = abs(c[0]) < 0.03 and 1.53 < c[1] < 1.6 and c[2] > -0.118 and c[2] < 0.0
            if c[1] > low and abs(c[0]) < 0.13 and (b.w[f][:, [hd, b.index["neck"]]].sum(1).mean() > 0.3 or c[1] < 1.56) and not inside:
                keep.append(i)
        p = self.skin.keep(keep)
        p.sharp, p.detail = 180, 0.9
        p.color = np.tile(np.asarray(color, float), (len(p.v), 1))
        return [p] + [self.eye(e.copy()) for e in self.eyes]

    def eye(self, p):
        """Looked at from in front: the iris is painted in the middle."""
        c, r = (p.v.max(0) + p.v.min(0)) / 2, (p.v.max(0) - p.v.min(0))[1] / 2
        # Eyes rest a little inward and down.
        p.uv = [np.clip(0.5 + (p.v[f][:, :2] - c[:2] + (np.sign(c[0]) * 0.0004, 0.0006)) / (2.1 * r), 0, 1) for f in p.f]
        p.sharp = 180
        return p

    def hands(self, mat="skin", color=(1, 1, 1), gap=0.0):
        b = self.b
        fingers = [i for i, n in enumerate(b.names) if n.split(".")[0].rstrip("123") in
                   ("hand", "thumb", "index", "middle", "ring", "little")]
        keep = []
        for i, f in enumerate(self.skin.f):
            t = self.along_arm(b.v[f].mean(0))[0]
            if b.w[f][:, fingers].sum(1).mean() > 0.5 or 1.7 < t and b.w[f][:, [b.index[f"{j}.{s}"] for j in ("wrist", "forearm") for s in "rl"]].sum(1).mean() > 0.5:
                keep.append(i)
        p = self.skin.keep(keep)
        p.mat, p.sharp = mat, 180
        p.color = np.tile(np.asarray(color, float), (len(p.v), 1))
        if gap:
            p.inflate(gap)
            self.limb_uv(p)
        return p

    # --- clothes cut from the suit ---

    def cut(self, test, gap, smooth=0, mat="cloth", color=(1, 1, 1), levels=0, rumple=0.0, cuff=None, hem=None):
        """Part of the suit let out by `gap` and eased by `smooth`."""
        s = self.suit.copy()
        s.mat = mat
        s.color = np.tile(np.asarray(color, float), (len(s.v), 1))
        p = s
        if smooth:
            p.smooth(smooth, 0.5)
        let = np.full(len(p.v), float(gap))
        if cuff:
            # Drawn in at the wrist, so no one looks up a sleeve.
            t = self.along_arm(self.suit.v)
            let = np.where(self.arm > 0.5, let * (1 - 0.85 * ease((t - cuff + 0.2) / 0.16)), let)
        if hem:
            let = np.where(self.arm < 0.4, let * ease((self.suit.v[:, 1] - hem + 0.03) / 0.1), let)
        p.inflate(let)
        keep = [i for i, f in enumerate(self.suit.f) if test(self.suit.v[f].mean(0), self.arm[f].mean())]
        p = p.keep(keep)
        if levels:
            p = subdivide(p, levels)
        if rumple:
            self.rumple(p, rumple)
        self.limb_uv(p)
        return p

    def shirt(self, mat, gap, color=(1, 1, 1), sleeve=1.95, low=0.93, smooth=4, collar=1.47, levels=0, rumple=0.0, drawn=True):
        def test(c, arm):
            if arm > 0.5:
                return self.along_arm(c)[0] < sleeve
            return c[1] > low and c[1] < collar + 0.6 * max(0, abs(c[0]) - 0.05)

        return self.cut(test, gap, smooth, mat, color, levels, rumple, cuff=sleeve if sleeve > 1.6 and drawn else None)

    def rumple(self, p, deep):
        """Cloth bloused over the belt and drawn into creases from the shoulders and arms."""
        n = p.normals()
        a = np.arctan2(p.v[:, 0], -p.v[:, 2])
        y = p.v[:, 1]
        arm = np.clip((np.abs(p.v[:, 0]) - 0.19) / 0.05, 0, 1)
        blouse = np.exp(-(((y - 1.085) / 0.035) ** 2)) * (1 - arm)
        drag = np.sin(y * 46 + np.abs(a) * 3.4 + 1.3 * np.sin(a * 3)) * np.exp(-(((y - 1.14) / 0.09) ** 2))
        long_ = np.sin(a * 9 + 1.7 * np.sin(y * 9)) * ease((1.36 - y) / 0.2)
        sleeve = np.sin(self.along_arm(p.v) * 24 + 3.5 * np.sin(a * 3)) * arm
        p.v = p.v + n * (deep * (1.1 * blouse * (1 + 0.35 * np.sin(a * 7)) + (0.34 * drag + 0.4 * long_) * (1 - arm) + 0.2 * sleeve))[:, None]

    def legs(self, mat, gap, color=(1, 1, 1), low=0.1, high=0.98, smooth=2):
        p = self.cut(lambda c, arm: arm < 0.4 and low < c[1] < high, gap, smooth, mat, color, hem=low if mat == "cloth" else None)
        if high < 0.9:
            # Thighs under a coat are a little slighter, so that they stay under it.
            for side in "rl":
                hip, knee = (self.b.landmarks[f"{side}-{k}"] for k in ("upper-leg", "knee"))
                on = p.v[:, 0] * hip[0] > 0
                t = (p.v - hip) @ (knee - hip) / ((knee - hip) @ (knee - hip))
                axis = hip + np.outer(t, knee - hip)
                slim = 0.16 * ease((1 - t) / 0.35) * on
                p.v = p.v + (axis - p.v) * slim[:, None]
        self.wear(p)
        return p

    def boots(self, height=0.34, color=BROWN, gap=0.009):
        p = self.cut(lambda c, arm: arm < 0.4 and c[1] < height, gap, 1, "leather", color)
        # A sole, and a toe with some shape to it.
        p.v[:, 1] = np.maximum(p.v[:, 1], 0.004)
        sole = p.v[:, 1] < 0.022
        p.color[sole] = DARK_BROWN * 0.6
        cuffs = []
        for s in ("r", "l"):
            c = self.b.landmarks[f"{s}-ankle"] * (1, 0, 1)
            knee = self.b.landmarks[f"{s}-knee"]
            at = c + (knee - c) * ((height - 0.01 - c[1]) / (knee[1] - c[1]))
            r = self.around_leg(s, height - 0.012, 12, gap + 0.004)
            cuffs.append(self.hoop(r, 0.02, 0.005, "leather", np.asarray(color) * 0.75))
        return merge(p, *cuffs)

    def around_leg(self, s, y, n, gap):
        c = self.b.landmarks[f"{s}-ankle"]
        k = self.b.landmarks[f"{s}-knee"]
        at = c + (k - c) * ((y - c[1]) / (k[1] - c[1]))
        out = []
        for a in np.arange(n) / n * TAU:
            d = np.array([math.sin(a), 0, -math.cos(a)])
            hit = self.dressed.bvh.ray_cast(tuple(at), tuple(d), 0.2)
            out.append(at + d * ((hit[3] if hit[0] is not None else 0.055) + gap))
        return np.array(out)

    def skirt(self, top, hem, gap, flare, folds, n=66, rows=12, seed=1, split=(), mat="cloth",
              color=(1, 1, 1), loose=1.0, sway=0.0, thick=0.0, fall=None, over=0.01, cloth="wool"):
        """Hangs cloth from the waist: `folds` metres deep at the hem, opened at the azimuths in
        `split` (degrees). With a name to `fall` under it is let fall on the legs."""
        r = np.random.default_rng(seed)
        a = np.arange(n) / n * TAU
        waves = [(k, r.uniform(0, TAU), r.uniform(0.5, 1)) for k in (5, 8, 11, 13, 17)]
        line = np.zeros(n)
        for k, ph, s in waves:
            # Pleats: rounded outside, creased inside.
            line += s * (1 - 2 * np.abs(np.sin((k * (a + 0.12 * np.sin(2 * a + ph)) + ph) / 2)) ** 0.75)
        line /= np.abs(line).max()
        # What is to fall may not depend on what else has fallen yet.
        under = self.dressed if fall else None
        base = self.around(top, n, gap, under)
        reach = np.hypot(base[:, 0], base[:, 2])
        body_rows = []
        widest = reach.copy()
        for i in range(rows + 1):
            t = i / rows
            y = top + (hem - top) * t
            if y > 0.8:
                here = self.around(max(y, 0.8), n, gap, under)
                widest = np.maximum(widest, np.hypot(here[:, 0], here[:, 2]))
            open_ = widest + flare * t ** 1.15 * (1 + 0.12 * np.cos(2 * a))
            rr = open_ + folds * ease(t * 1.6) * line * (0.35 + 0.65 * t)
            for s in split:
                # The edges of a slit fall open.
                d = np.abs((np.degrees(a) - s + 180) % 360 - 180)
                rr += 0.014 * t * np.exp(-((d / 13) ** 2))
            low = y + 0.012 * t * np.cos(3 * a + seed) - sway * t * np.cos(a)
            body_rows.append(np.c_[np.sin(a) * rr, low, -np.cos(a) * rr])
        p = grid(body_rows, closed=True, mat=mat, color=color)
        for s in split:
            p = slit(p, n, rows, int(round(s / 360 * n)) % n, max(2, int(rows * 0.3)))
        p = orient_out(p)
        cylinder_uv(p)
        if fall:
            self.hang(fall, p, over, {"top": 0.034}, cloth)
        self.skirt_weights(p, loose=loose, split=split)
        if fall:
            self.worn.append(p)
        if thick:
            p = thicken(p, thick)
        p.sharp = 75
        return p

    def hoop(self, loop, height, thick, mat, color, weights=None):
        """A strap round a loop of points."""
        loop = np.asarray(loop)
        c = loop.mean(0)
        out = loop - c
        out[:, 1] = 0
        out /= np.linalg.norm(out, axis=1, keepdims=True)
        h = UP * height / 2
        rows = [loop - h, loop - h + out * thick, loop + h + out * thick, loop + h]
        p = grid(rows, closed=True, mat=mat, color=color, sharp=40)
        p = orient_out(p)
        cylinder_uv(p, centre=c * (1, 0, 1))
        p.w = self.dressed.weights(p.v, 8) if weights is None else np.tile(weights, (len(p.v), 1))
        return p

    def bone(self, name):
        w = np.zeros(len(self.b.names))
        w[self.b.index[name]] = 1
        return w

    def belt(self, y=1.03, height=0.038, color=DARK_BROWN, buckle=BRASS, tongue=0.26):
        w = 0.55 * self.bone("pelvis") + 0.45 * self.bone("belly")
        loop = self.around(y, 40, 0.003)
        strap = self.hoop(loop, height, 0.005, "leather", color, w)
        front = loop[0] + (0.02, 0, -0.008)
        t = np.linspace(0, 1, 7)[:, None]
        path = front + t * (0.03, -tongue, -0.012) + np.sin(t * 3) * (0.0, 0, -0.012)
        tail = ribbon(path, height * 0.8, (0, 0, -1), 0.004, mat="leather", color=color)
        q = self.skirt_weights(tail, top=y - 0.01)
        plate = box((0.024, height * 0.62, 0.004), front - (0.02, 0, 0), mat="steel", color=buckle)
        hole = box((0.013, height * 0.36, 0.0046), front - (0.02, 0, 0), mat="leather", color=np.asarray(color) * 0.5)
        end = box((0.012, 0.014, 0.004), path[-1] - (0, 0.008, 0), mat="steel", color=buckle)
        for x in (plate, hole):
            x.w = np.tile(w, (len(x.v), 1))
        end.w = np.tile(q.w[-1], (len(end.v), 1))
        return [merge(strap, q, hole), merge(plate, end)]

    def scabbard(self, length=0.8, color=DARK_BROWN, trim=BRASS, curve=0.0):
        a = np.array([-0.205, 1.0, -0.06])
        d = np.array([-0.16, -0.86, 0.5])
        d /= np.linalg.norm(d)
        t = np.linspace(0, 1, 9)
        path = a + np.outer(t * length, d) + np.outer(curve * t**2, (0, 0.35, 0.94))
        r = 0.026 - 0.008 * t
        sheath = tube(path, r, 10, flat=0.42, up=(1, 0, 0), mat="leather", color=color)
        cylinder_uv(sheath, -d, a)
        mouth = tube(path[:2] * (1, 1, 1), 0.0285, 10, flat=0.46, up=(1, 0, 0), mat="steel", color=trim)
        mouth.v = a + (mouth.v - a) * 1.0 - d * 0.0
        mouth = tube([a - d * 0.004, a + d * 0.045], 0.0285, 10, flat=0.48, up=(1, 0, 0), mat="steel", color=trim)
        chape = tube([path[-1] - d * 0.075, path[-1] + d * 0.012], [0.0215, 0.012], 10, flat=0.5, up=(1, 0, 0), mat="steel", color=trim)
        straps = [tube([a + d * k - (0, 0, 0), a + d * (k + 0.028)], 0.029, 10, flat=0.5, up=(1, 0, 0), mat="leather", color=np.asarray(color) * 0.7) for k in (0.07, 0.2)]
        leather = merge(sheath, *straps)
        metal = merge(mouth, chape)
        flat_uv(metal)
        w = 0.75 * self.bone("pelvis") + 0.25 * self.bone("thigh.l")
        for x in (leather, metal):
            x.w = np.tile(w, (len(x.v), 1))
        return [leather, metal]

    def strip(self, piece, *covers, deep=0.05, low=-1):
        """Leaves out what is hidden under the covers."""
        from mathutils import Vector
        from mathutils.bvhtree import BVHTree

        v, f, n = [], [], 0
        for c in covers:
            v += [Vector(x) for x in c.v]
            f += [[i + n for i in x] for x in c.f]
            n += len(c.v)
        tree = BVHTree.FromPolygons(v, f)
        normal = piece.normals()
        hidden = np.array([tree.ray_cast(Vector(x + m * -0.012), Vector(m), deep + 0.012)[0] is not None for x, m in zip(piece.v, normal)])
        hidden &= (piece.v[:, 1] > low) | (np.abs(piece.v[:, 0]) > 0.3)
        # One ring more than is hidden stays, so nothing gapes at the edge.
        edge = hidden.copy()
        for x in piece.f:
            if not all(hidden[x]):
                edge[x] = False
        return piece.keep([i for i, x in enumerate(piece.f) if not all(edge[x])])

    # --- round the head ---

    def hood(self, gap, low=-52, face=(50, 1.535, 1.705), mat="mail", color=(1, 1, 1), n=44, rows=26, reach=0.27, smooth=3, top=90, spread=0.006):
        """A coif: over the crown, round the face and out over the shoulders."""
        c = self.centre
        pts = []
        for e in np.radians(np.linspace(low, top - 2, rows)):
            for a in np.arange(n) / n * TAU:
                d = np.array([math.sin(a) * math.cos(e), math.sin(e), -math.cos(a) * math.cos(e)])
                r = self.bust.ray(c, d, 0.5) or 0.12
                if e < math.radians(-12):
                    # Down the neck, into the collar of the mantle.
                    r = min(r, 0.112 / math.cos(e))
                out = gap + spread * ease((-math.degrees(e) - 12) / 22)
                pts.append(c + d * (min(r, reach) + out))
        rowed = np.array(pts).reshape(rows, n, 3)
        p = grid(list(rowed), closed=True, mat=mat, color=color)
        crown = len(p.v)
        p.v = np.r_[p.v, [rowed[-1].mean(0) + UP * 0.002]]
        p.color = np.r_[p.color, p.color[:1]]
        for j in range(n):
            p.f.append([(rows - 1) * n + j, (rows - 1) * n + (j + 1) % n, crown])
            p.uv.append(np.zeros((3, 2)))
        p = orient_out(p, c)
        hem = np.zeros(len(p.v), bool)
        hem[:n] = True
        p.smooth(smooth, 0.5, hem)
        p.w = self.bust.weights(p.v, 10, 1.5)
        trims = []
        if face:
            half, chin, brow = face
            p, *trims = oval(p, c, half, (chin + brow) / 2, (brow - chin) / 2, ("leather", DARK_BROWN) if mat == "mail" else ("cloth", np.asarray(color) * 0.7))
        cylinder_uv(p, centre=c * (1, 0, 1))
        p.sharp = 80
        return [p, *trims]

    def beneath(self, p, hem, keep=0.06, slits=()):
        """An inner skirt as far as it shows below an outer one that ends at `hem`, or in its slits."""
        def shows(c):
            az = np.degrees(np.arctan2(c[0], -c[2]))
            return c[1] < hem + keep or any(abs((az - s + 180) % 360 - 180) < 12 for s in slits)

        return p.where(shows)

    def mantle(self, mat="mail", color=(1, 1, 1), wide=0.2, over=0.026, cloth=None, name=None):
        """The skirt of a coif: a round of cloth or mail fallen over the shoulders and whatever is
        worn on them."""
        n, rows = 72, 12
        c = self.centre
        out = []
        for i in range(rows + 1):
            # From under the coif straight out, over the shoulders.
            r = 0.108 + wide * i / rows
            q = ring(r, r * (0.96 + 0.04 * i / rows), 1.522 - 0.012 * i / rows, n, (0, c[2] + 0.012))
            out.append(q)
        p = orient(grid(out, closed=True, mat=mat, color=color))
        if p.normals()[:, 1].mean() < 0:
            p.flip()
        # Rows of rings run round the neck.
        tile = TILES.get(mat, 0.2)
        turn = round(0.2 * TAU / tile) * tile

        def fn(x):
            x = x - (0, 0, c[2] + 0.012)
            return np.c_[np.arctan2(x[:, 0], -x[:, 2]) / TAU * turn, np.hypot(x[:, 0], x[:, 2])]

        fn.turn = turn
        p.project_uv(fn)
        self.hang(name or f"mantle.{cloth or mat}", p, over, {"neck_ring": 0.006}, cloth or mat, gap=0.009)
        p.w = self.dressed.weights(p.v, 8)
        p.sharp = 180
        self.worn.append(p)
        return p

    def rigid(self, *pieces, bone="head"):
        for p in pieces:
            p.w = np.tile(self.bone(bone), (len(p.v), 1))
        return list(pieces)

    def beard(self, color, length=0.02, moustache=True):
        b = self.b
        c = self.centre

        def on(x):
            jaw = x[1] < 1.572 - 0.25 * max(0, -x[2] - 0.12) and x[1] > 1.497 and x[2] < -0.02
            lips = abs(x[0]) < 0.024 and 1.548 < x[1] < 1.567
            lip = moustache and 1.565 < x[1] < 1.579 and abs(x[0]) < 0.034 and x[2] < -0.12
            return (jaw and not lips or lip) and abs(x[0]) < 0.085

        p = self.face()[0].where(on)
        p.mat = "hair"
        edge = p.border()
        r = np.random.default_rng(3)
        grow = np.where(edge, 0.0006, 0.004 + length * np.exp(-((p.v[:, 1] - 1.512) / 0.028) ** 2) * np.exp(-((p.v[:, 0]) / 0.045) ** 2))
        p.inflate(grow * r.uniform(0.75, 1.25, len(p.v)))
        p.v[:, 1] -= np.where(edge, 0, grow * 0.5)
        p.color = np.tile(np.asarray(color, float), (len(p.v), 1)) * r.uniform(0.8, 1.15, (len(p.v), 1))
        p.sharp = 180
        return cylinder_uv(p, centre=c * (1, 0, 1))


def orient_out(p, centre=None):
    """Faces of a wrap turned away from the axis (or a centre)."""
    c = p.v.mean(0) if centre is None else centre
    s = 0
    for f in p.f[:: max(1, len(p.f) // 200)]:
        q = p.v[f]
        n = np.cross(q[1] - q[0], q[2] - q[0])
        out = q.mean(0) - c
        if centre is None:
            out[1] = 0
        s += np.sign(n @ out)
    return p.flip() if s < 0 else p


def slit(p, n, rows, column, start):
    """Parts a closed grid along a column below row `start`."""
    v, extra = p.v, {}
    new_v, new_c = list(p.v), list(p.color)
    for i in range(start + 1, rows + 1):
        k = i * n + column
        extra[k] = len(new_v)
        side = np.array([v[k][2], 0, -v[k][0]])
        side /= np.linalg.norm(side)
        gap = 0.012 * (i - start) / (rows - start)
        new_v.append(v[k] + side * gap)
        new_v[k] = v[k] - side * gap
        new_c.append(p.color[k])
    faces = []
    for q, f in enumerate(p.f):
        col = q % n
        faces.append([extra.get(i, i) for i in f] if col == (column - 1) % n and q // n >= start else f)
    # Which side each copy belongs to only matters for its offset; swap if they crossed.
    p.v, p.color, p.f = np.array(new_v), np.array(new_c), faces
    a = extra.get(rows * n + column)
    if a is not None:
        left = p.v[rows * n + (column - 1) % n]
        if np.linalg.norm(left - p.v[a]) > np.linalg.norm(left - p.v[rows * n + column]):
            for k, e in extra.items():
                p.v[[k, e]] = p.v[[e, k]]
    return p


def ribbon(path, width, out, thick, **kw):
    """A flat strap along a path, facing `out`."""
    path = np.asarray(path, float)
    out = np.asarray(out, float)
    d = np.gradient(path, axis=0)
    side = np.cross(d, out)
    side /= np.linalg.norm(side, axis=1, keepdims=True)
    o = out * thick / 2
    rows = [np.array([c - s * width / 2 - o, c + s * width / 2 - o, c + s * width / 2 + o, c - s * width / 2 + o]) for c, s in zip(path, side)]
    p = grid(rows, closed=True, sharp=40, **kw)
    p = orient(p)
    return flat_uv(p)


# --- Helmets -------------------------------------------------------------------------------

CX, CZ = 0.0, -0.052


def shell(rows, n, mat="steel", color=IRON, keel=0.0, sharp=40):
    """Rings (half width, half depth, y) into a helmet's wall, the front drawn to a keel."""
    out = []
    for rx, rz, y in rows:
        r = ring(rx, rz, y, n, (CX, CZ))
        a = np.arange(n) / n * TAU
        a = np.minimum(a, TAU - a)
        r[:, 2] -= keel * np.exp(-((a / 0.4) ** 2))
        out.append(r)
    p = grid(out, closed=True, mat=mat, color=color, sharp=sharp)
    p = orient_out(p, np.array([CX, rows[len(rows) // 2][2], CZ]))
    return cylinder_uv(p, centre=(CX, 0, CZ))


def cap(rx, rz, y, rise, n, mat="steel", color=IRON, keel=0.0, rings=4):
    rows = [(rx * math.cos(k / rings * math.pi / 2 * 0.98), rz * math.cos(k / rings * math.pi / 2 * 0.98),
             y + rise * math.sin(k / rings * math.pi / 2)) for k in range(rings + 1)]
    return shell(rows, n, mat, color, keel)


def on_wall(rows, keel, az, y, lift=0.0):
    """The point of a helmet's wall at an azimuth (degrees) and height, and its outward way."""
    ys = [r[2] for r in rows]
    rx = np.interp(y, ys, [r[0] for r in rows])
    rz = np.interp(y, ys, [r[1] for r in rows])
    a = math.radians(az)
    x, z = math.sin(a) * rx, -math.cos(a) * rz
    z -= keel * math.exp(-((a / 0.4) ** 2))
    n = np.array([math.sin(a) / rx, 0, -math.cos(a) / rz])
    n /= np.linalg.norm(n)
    return np.array([CX + x, y, CZ + z]) + n * lift, n


def wall_strip(rows, keel, points, width, lift, across=(0, 1, 0), **kw):
    """A band riveted along (azimuth, y) points on a helmet's wall."""
    path, outs = zip(*[on_wall(rows, keel, a, y, lift) for a, y in points])
    path, outs = np.array(path), np.array(outs)
    d = np.gradient(path, axis=0)
    side = np.cross(d, outs)
    side /= np.linalg.norm(side, axis=1, keepdims=True)
    t = lift + 0.004
    r = [np.array([c - s * width / 2 - o * t, c - s * width / 2, c + s * width / 2, c + s * width / 2 - o * t]) for c, s, o in zip(path, side, outs)]
    p = grid(r, closed=False, sharp=35, **kw)
    m = p.f[len(p.f) // 2]
    q = p.v[m]
    if np.cross(q[1] - q[0], q[2] - q[0]) @ outs[len(outs) // 2] < 0:
        p.flip()
    return flat_uv(p)


def rivets(spots, radius=0.0042, color=IRON):
    out = []
    for at, n in spots:
        b = ball(radius, at + n * radius * 0.2, 6, mat="steel", color=color)
        out.append(b)
    return flat_uv(merge(*out))


def great_helm(trim=BRASS, color=IRON):
    """A flat-topped pot helm of about 1190 with a brass cross over the face."""
    keel = 0.016
    rows = [(0.112, 0.135, 1.492), (0.110, 0.132, 1.52), (0.1075, 0.127, 1.60), (0.1065, 0.1245, 1.662),
            (0.104, 0.122, 1.70), (0.100, 0.118, 1.755), (0.097, 0.1145, 1.786)]
    wall = shell(rows, 36, color=color, keel=keel)
    lid = cap(0.0995, 0.117, 1.779, 0.022, 36, color=color, keel=keel, rings=3)
    rim = shell([(0.1135, 0.1365, 1.488), (0.1165, 0.1395, 1.492), (0.1165, 0.1395, 1.499), (0.113, 0.136, 1.503)], 36, color=color, keel=keel)
    lip = shell([(0.099, 0.1165, 1.77), (0.1025, 0.12, 1.772), (0.1025, 0.12, 1.784), (0.0985, 0.116, 1.788)], 36, color=color, keel=keel)
    brow = 1.672
    span = lambda a0, a1, y, k=13: [(a, y) for a in np.linspace(a0, a1, k)]
    band_up = wall_strip(rows, keel, span(-74, 74, brow + 0.0155, 17), 0.017, 0.004, mat="steel", color=trim)
    band_low = wall_strip(rows, keel, span(-74, 74, brow - 0.0155, 17), 0.017, 0.004, mat="steel", color=trim)
    post = wall_strip(rows, keel, [(0, y) for y in np.linspace(1.505, 1.77, 9)], 0.03, 0.0052, mat="steel", color=trim)
    ends = [wall_strip(rows, keel, [(s * 73, y) for y in np.linspace(brow - 0.03, brow + 0.03, 4)], 0.026, 0.0052, mat="steel", color=trim) for s in (-1, 1)]
    slot = [wall_strip(rows, keel, span(s * 9, s * 62, brow, 7), 0.0125, 0.0012, mat="void", color=BLACK) for s in (-1, 1)]
    holes = []
    for s in (-1, 1):
        for i in range(3):
            for j in range(4):
                at, n = on_wall(rows, keel, s * (17 + 9 * j), 1.60 - 0.024 * i, 0.0012)
                holes.append(disc(at, n, 0.0038, mat="void", color=BLACK))
    spots = [on_wall(rows, keel, a, brow + 0.0155 * s, 0.004) for a in (-60, -42, -24, 24, 42, 60) for s in (-1, 1)]
    spots += [on_wall(rows, keel, 0, y, 0.0055) for y in (1.52, 1.56, 1.6, 1.71, 1.75)]
    spots += [on_wall(rows, keel, a, 1.763, 0.001) for a in range(30, 350, 32)]
    back = wall_strip(rows, keel, [(180, y) for y in np.linspace(1.5, 1.77, 6)], 0.024, 0.003, mat="steel", color=np.asarray(color) * 0.92)
    return [merge(wall, lid, rim, lip, back), merge(band_up, band_low, post, *ends), rivets(spots, color=trim), merge(*slot, *holes)]


def disc(at, n, r, k=7, **kw):
    n = n / np.linalg.norm(n)
    a = np.cross(n, (0, 1, 0))
    a /= np.linalg.norm(a)
    b = np.cross(n, a)
    t = np.arange(k) / k * TAU
    v = np.r_[[at], at + r * (np.outer(np.cos(t), a) + np.outer(np.sin(t), b))]
    f = [[0, 1 + i, 1 + (i + 1) % k] for i in range(k)]
    p = Piece(v, f, **kw)
    if np.cross(v[f[0][1]] - v[0], v[f[0][2]] - v[0]) @ n < 0:
        p.flip()
    return p


def dome(rows, n=32, color=IRON, mat="steel"):
    p = shell(rows, n, mat, color)
    k = len(p.v)
    top = np.array([CX, rows[-1][2] + 0.001, CZ])
    p.v = np.r_[p.v, [top]]
    p.color = np.r_[p.color, p.color[:1]]
    last = (len(rows) - 1) * n
    for j in range(n):
        p.f.append([last + (j + 1) % n, last + j, k])
        p.uv.append(np.zeros((3, 2)))
    return p


def kettle_hat(color=IRON, trim=IRON):
    """A broad-brimmed iron hat."""
    crown = [(0.104, 0.124, 1.672), (0.104, 0.124, 1.70), (0.0985, 0.118, 1.735), (0.084, 0.101, 1.768), (0.058, 0.07, 1.79), (0.025, 0.03, 1.8)]
    brim_top = [(0.104, 0.124, 1.676), (0.13, 0.15, 1.668), (0.158, 0.178, 1.65), (0.172, 0.192, 1.636), (0.174, 0.194, 1.632), (0.172, 0.192, 1.630)]
    brim_low = [(0.172, 0.192, 1.630), (0.156, 0.176, 1.645), (0.129, 0.149, 1.662), (0.102, 0.122, 1.668)]
    brim = shell(brim_top + brim_low[1:], 36, color=color)
    band = shell([(0.1055, 0.1255, 1.672), (0.107, 0.127, 1.675), (0.107, 0.127, 1.692), (0.105, 0.125, 1.695)], 36, color=np.asarray(trim) * 0.9)
    ridge = [wall_strip(crown, 0, [(a, y) for y in np.linspace(1.69, 1.785, 7)], 0.016, 0.003, mat="steel", color=np.asarray(trim) * 0.92) for a in (0, 90, 180, 270)]
    spots = [on_wall(crown, 0, a, 1.684, 0.003) for a in range(0, 360, 30)]
    return [merge(dome(crown, 36, color), brim, band, *ridge), rivets(spots, color=trim)]


def nasal_helm(color=IRON, trim=IRON):
    """A conical helm with a bar over the nose."""
    rows = [(0.105, 0.126, 1.655), (0.105, 0.126, 1.69), (0.099, 0.119, 1.725), (0.083, 0.1, 1.765), (0.055, 0.067, 1.805), (0.022, 0.027, 1.835)]
    band = shell([(0.106, 0.127, 1.652), (0.1085, 0.1295, 1.655), (0.1085, 0.1295, 1.678), (0.1065, 0.1275, 1.681)], 36, color=trim)
    ribs = [wall_strip(rows, 0, [(a, y) for y in np.linspace(1.675, 1.828, 9)], 0.02, 0.003, mat="steel", color=np.asarray(trim) * 0.95) for a in (0, 90, 180, 270)]
    front = CZ - 0.13
    nose = ribbon([(0, 1.678, front), (0, 1.64, front - 0.003), (0, 1.605, front - 0.013), (0, 1.578, front - 0.016)], 0.021, (0, 0, -1), 0.005, mat="steel", color=trim)
    spots = [on_wall(rows, 0, a, 1.667, 0.004) for a in range(15, 360, 30)]
    return [merge(dome(rows, 36, color), band, *ribs, nose), rivets(spots, color=trim)]


def spired_helm(color=IRON, trim=GOLD, plume=None, height=1.0):
    """A tall fluted helm with a gilded brow and a finial, as Mamluk smiths made them."""
    base = [(0.104, 0.125, 1.66), (0.105, 0.126, 1.69), (0.101, 0.121, 1.725), (0.087, 0.104, 1.765), (0.064, 0.077, 1.805), (0.036, 0.043, 1.845), (0.014, 0.017, 1.88), (0.007, 0.008, 1.91)]
    rows = [(x, z, 1.66 + (y - 1.66) * height) for x, z, y in base]
    n = 48
    p = dome(rows, n, color)
    # Flutes run up to the point.
    a = np.arctan2(p.v[:, 0] - CX, -(p.v[:, 2] - CZ))
    r = np.hypot(p.v[:, 0] - CX, p.v[:, 2] - CZ)
    wave = 0.045 * np.cos(a * 16) * ease((p.v[:, 1] - 1.7) / 0.03) * ease((1.87 - p.v[:, 1]) / 0.04)
    p.v[:, 0] = CX + (p.v[:, 0] - CX) * (1 + wave)
    p.v[:, 2] = CZ + (p.v[:, 2] - CZ) * (1 + wave)
    top = rows[-1][2]
    band = shell([(0.105, 0.126, 1.655), (0.109, 0.13, 1.658), (0.109, 0.13, 1.695), (0.106, 0.127, 1.7)], 40, color=trim)
    line = shell([(0.1095, 0.1305, 1.672), (0.1115, 0.1325, 1.6745), (0.1095, 0.1305, 1.677)], 40, color=np.asarray(trim) * 0.6)
    ball_ = ball(0.012, (CX, top + 0.004, CZ), 10, mat="steel", color=trim)
    pin = lathe([(0.006, top + 0.01), (0.004, top + 0.04), (0.001, top + 0.065)], 8, (CX, CZ), mat="steel", color=trim)
    brow = ribbon([(0, 1.688, CZ - 0.132), (0, 1.65, CZ - 0.136), (0, 1.612, CZ - 0.146), (0, 1.588, CZ - 0.149)], 0.014, (0, 0, -1), 0.005, mat="steel", color=trim)
    out = [p, flat_uv(merge(band, line, ball_, pin, brow))]
    if plume is not None:
        path = np.array([[CX, top + 0.05 + 0.16 * t - 0.12 * t * t, CZ + 0.02 + 0.2 * t * t] for t in np.linspace(0, 1, 8)])
        q = tube(path, [0.006, 0.014, 0.02, 0.023, 0.023, 0.02, 0.014, 0.004], 8, mat="hair", color=plume)
        out.append(cylinder_uv(q, centre=(CX, 0, CZ)))
    return out


def veil(t, gap=0.012, low=1.44, face=(42, 1.52), mat="mail", color=(1, 1, 1)):
    """Mail hanging from a helmet's brow over ears, neck and shoulders, open at the face."""
    c = t.centre
    n, rows = 40, 9
    out = []
    for i in range(rows + 1):
        s = i / rows
        y = 1.672 + (low - 1.672) * s
        r = []
        for a in np.arange(n) / n * TAU:
            d = np.array([math.sin(a), 0, -math.cos(a)])
            hit = t.bust.ray((CX, y, CZ), d, 0.5) or 0.1
            r.append(min(max(hit, 0.1), 0.17 + 0.03 * s) + gap)
        r = np.array(r)
        for _ in range(4):
            r = np.maximum(r, (np.roll(r, 1) + np.roll(r, -1)) / 2)
        r += 0.006 * s * np.cos(np.arange(n) / n * TAU * 9)
        a = np.arange(n) / n * TAU
        out.append(np.c_[CX + np.sin(a) * r, np.full(n, y), CZ - np.cos(a) * r])
    p = orient_out(grid(out, closed=True, mat=mat, color=color))
    half, chin = face
    p.w = np.tile(t.bone("head"), (len(p.v), 1))
    low_ = ease((1.6 - p.v[:, 1]) / 0.16)[:, None]
    p.w = p.w * (1 - low_) + low_ * t.bust.weights(p.v, 12, 1)
    p, *trims = oval(p, (CX, 0, CZ), half, 1.625, 1.625 - chin, ("leather", DARK_BROWN) if mat == "mail" else ("cloth", np.asarray(color) * 0.75), open_top=True)
    cylinder_uv(p, centre=(CX, 0, CZ))
    p.sharp = 80
    return [p, *trims]


def turban(color, cap_color, around=1.0, seed=4, tail=True):
    """Cloth wound round a cap in overlapping turns."""
    r = np.random.default_rng(seed)
    crown = [(0.099, 0.119, 1.66), (0.099, 0.119, 1.70), (0.09, 0.108, 1.745), (0.066, 0.08, 1.782), (0.03, 0.036, 1.8)]
    felt = dome(crown, 28, cap_color, "cloth")
    turns = []
    for i in range(7):
        tilt, lead = r.uniform(-0.24, 0.24), r.uniform(0, TAU)
        y = 1.672 + 0.0125 * i
        swell = math.sin((i + 0.7) / 7.4 * math.pi)
        rx, rz = 0.103 + 0.016 * swell * around, 0.124 + 0.016 * swell * around
        a = np.linspace(0, TAU, 33) + np.pi
        path = np.c_[np.sin(a) * rx, y + tilt * 0.075 * np.sin(a + lead) + 0.002 * np.sin(5 * a + lead), CZ - np.cos(a) * rz]
        w = (0.0155 + 0.004 * r.random()) * (0.85 + 0.25 * around)
        q = tube(path, w * (1 + 0.1 * np.sin(4 * a + lead)), 7, flat=1.35, caps=False, mat="cloth", color=np.asarray(color) * r.uniform(0.9, 1.05), up=(0, 1, 0))
        turns.append(q)
    out = merge(felt, *turns)
    for k, f in enumerate(out.f):
        q = out.v[f]
        a = np.unwrap(np.arctan2(q[:, 0], -(q[:, 2] - CZ))) * 0.12
        out.uv[k] = np.c_[a, q[:, 1]]
    pieces = [out]
    if tail:
        s = np.linspace(0, 1, 8)
        path = np.c_[0.03 + 0.03 * s, 1.7 - 0.31 * s, CZ + 0.13 + 0.05 * np.sin(s * 2.2)]
        rows = []
        for c, k in zip(path, s):
            half = 0.02 + 0.028 * k
            x = np.linspace(-1, 1, 6)
            rows.append(np.c_[c[0] + x * half, np.full(6, c[1]), c[2] + 0.006 * np.cos(x * 5 + 1)])
        q = thicken(grid(rows, closed=False, mat="cloth", color=np.asarray(color) * 0.95), 0.003)
        flat_uv(q)
        pieces.append(q)
    return pieces


# --- Arms ----------------------------------------------------------------------------------
# Drawn about their joint: the grip at the origin, the point toward +y, edges toward +-x.


def blade(length, width, tip, start=0.07, curve=0.0, thick=0.0034, fuller=True, sections=12, color=IRON, broad=None):
    rows = []
    for i in range(sections + 1):
        t = i / sections
        y = start + (length - start) * t
        w = (width + (tip - width) * t) / 2
        if broad:
            w = np.interp(t, *broad) / 2
        point = 1 - ease((t - 0.9) / 0.1) if curve == 0 else 1 - ease((t - 0.84) / 0.16)
        w = max(w * max(point, 0) ** 0.6, 0.0006)
        z = thick * (1 - 0.5 * t) * max(point, 0.12)
        x = curve * t * t
        hollow = 0.45 if fuller and t < 0.72 else 1.0
        rows.append(np.array([[x - w, y, 0], [x - w * 0.35, y, z], [x, y, z * hollow], [x + w * 0.35, y, z],
                              [x + w, y, 0], [x + w * 0.35, y, -z], [x, y, -z * hollow], [x - w * 0.35, y, -z]]))
    p = orient(grid(rows, closed=True, mat="steel", color=color, sharp=18))
    return flat_uv(p)


def grip(low, high, r=0.0125, color=DARK_BROWN, mat="leather"):
    k = 12
    t = np.linspace(0, 1, k)
    path = np.c_[np.zeros(k), low + (high - low) * t, np.zeros(k)]
    p = tube(path, r * (1 + 0.12 * np.sin(t * math.pi) + 0.05 * (np.arange(k) % 2)), 8, flat=0.8, up=(0, 0, 1), mat=mat, color=color)
    return cylinder_uv(p)


def cross_guard(y, half, r=0.007, bend=0.0, color=IRON):
    x = np.linspace(-1, 1, 7)
    path = np.c_[x * half, y + bend * x**2, np.zeros(7)]
    return flat_uv(tube(path, r * (0.85 + 0.3 * np.abs(x)), 6, up=(0, 0, 1), mat="steel", color=color))


def pommel(y, r, color, flat=0.55):
    return flat_uv(ball(r, (0, y, 0), 12, (1, 1, flat), mat="steel", color=color))


def arming_sword(length=0.86, trim=IRON):
    return [merge(blade(length, 0.05, 0.03), cross_guard(0.066, 0.095, color=trim), pommel(-0.108, 0.024, trim)), grip(-0.09, 0.062)]


def great_sword(length=1.12):
    # Held by the leading hand under the guard; the grip runs back to the pommel.
    return [merge(blade(length, 0.056, 0.032, sections=14), cross_guard(0.066, 0.125, 0.0085), pommel(-0.265, 0.028, IRON)), grip(-0.245, 0.06, 0.0135)]


def sabre(length=0.84):
    return [merge(blade(length, 0.036, 0.034, curve=0.1, fuller=False, sections=14), cross_guard(0.064, 0.062, 0.0065, -0.012, GOLD), pommel(-0.094, 0.018, GOLD, 0.8)), grip(-0.085, 0.06, 0.012, BLACK * 3)]


def falchion(length=0.72):
    return [merge(blade(length, 0.045, 0.06, curve=0.03, fuller=False, broad=([0, 0.45, 0.78, 1], [0.042, 0.05, 0.072, 0.05])), cross_guard(0.062, 0.06, 0.0065), pommel(-0.095, 0.019, IRON)), grip(-0.085, 0.06)]


def dagger(length=0.4):
    return [merge(blade(length, 0.032, 0.02, fuller=False, sections=7), cross_guard(0.055, 0.042, 0.0055), pommel(-0.075, 0.015, IRON)), grip(-0.068, 0.052, 0.011)]


def spear(length=1.55, butt=-0.95, color=srgb(0xC09A68), pennon=None):
    t = np.linspace(0, 1, 9)
    shaft = tube(np.c_[0 * t, butt + (length - 0.24 - butt) * t, 0 * t], 0.0135 - 0.002 * t, 8, up=(0, 0, 1), mat="wood", color=color)
    cylinder_uv(shaft)
    h = length - 0.27
    head = blade(length, 0.05, 0.02, start=h + 0.06, fuller=False, thick=0.0055, sections=8, broad=([0, 0.22, 0.6, 1], [0.018, 0.056, 0.036, 0.004]))
    socket = flat_uv(lathe([(0.016, h - 0.02), (0.014, h + 0.03), (0.0085, h + 0.075)], 8, mat="steel", color=IRON))
    foot = flat_uv(lathe([(0.004, butt - 0.045), (0.012, butt), (0.0145, butt + 0.03)], 8, mat="steel", color=DARK_IRON))
    out = [merge(head, socket, foot), shaft]
    if pennon is not None:
        s = np.linspace(0, 1, 9)
        rows = []
        for y, half in ((h - 0.03, 0), (h - 0.24, 1)):
            z = np.zeros(9)
            rows.append(np.c_[0.015 + s * 0.42, y + (0.5 - half) * -0.0 + (0.5 - half) * -0.1 * s, 0.03 * np.sin(s * 7) * s])
        flag = thicken(grid([rows[0], (rows[0] + rows[1]) / 2, rows[1]], closed=False, mat="cloth", color=pennon), 0.002)
        out.append(flat_uv(flag))
    return out


def axe(length=0.92, color=srgb(0xA87E50)):
    t = np.linspace(0, 1, 9)
    haft = tube(np.c_[0 * t, -0.42 + (length + 0.38) * t, 0 * t], 0.0155, 8, flat=0.75, up=(0, 0, 1), mat="wood", color=color)
    cylinder_uv(haft)
    y = length - 0.09
    # The bearded blade in outline, thinning to its edge.
    outline = [(-0.02, 0.045), (0.03, 0.04), (0.085, 0.075), (0.135, 0.115), (0.15, 0.05), (0.152, -0.03), (0.142, -0.115), (0.085, -0.07), (0.035, -0.035), (-0.02, -0.045)]
    o = np.array(outline)
    z = np.interp(o[:, 0], [-0.02, 0.035, 0.12, 0.152], [0.017, 0.012, 0.0035, 0.0004])
    front, back = np.c_[o[:, 0], y + o[:, 1], z], np.c_[o[:, 0], y + o[:, 1], -z]
    n = len(o)
    v = np.r_[front, back]
    f = [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)]
    pairs = [(0, 1, 8, 9), (1, 2, 7, 8), (2, 3, 4), (2, 4, 5, 7), (5, 6, 7)]
    f += [list(q) for q in pairs] + [[n + i for i in q[::-1]] for q in pairs]
    head = flat_uv(orient(Piece(v, f, mat="steel", color=IRON, sharp=30)))
    band = [flat_uv(lathe([(0.0165, a), (0.018, a + 0.004), (0.018, a + 0.02), (0.0165, a + 0.024)], 8, mat="steel", color=GOLD)) for a in (y - 0.09, y + 0.055)]
    wrap = grip(-0.16, 0.1, 0.0165, DARK_BROWN)
    return [merge(head, *band), haft, wrap]


def curved_board(outline, bow, thick, front_uv, rows=14, cols=11, rim=0.008, rim_color=TAN, rim_mat="leather", dome_=0.0):
    """A shield: outline(y in 0..1 from the top) gives (y, half width); bowed about its length."""
    ys = np.linspace(0, 1, rows)
    pts = []
    for t in ys:
        y, half = outline(t)
        x = np.linspace(-1, 1, cols) * half
        z = x**2 * bow * 4 + dome_ * (y * y)
        pts.append(np.c_[x, np.full(cols, y), z])
    P = np.array(pts)
    front = grid(list(P), closed=False, mat="livery")
    front.uv = [np.array([front_uv(front.v[i]) for i in f]) for f in front.f]
    if (front.normals()[len(front.v) // 2] @ (0, 0, -1)) < 0:
        front.flip()
    back = front.copy()
    back.v = back.v + (0, 0, thick)
    back.flip()
    back.mat, back.color = "wood", np.tile(srgb(0xB58E5E), (len(back.v), 1))
    back.uv = [back.v[f][:, :2] for f in back.f]
    edge = np.r_[P[0], P[1:-1, -1], P[-1][::-1], P[1:-1, 0][::-1]]
    keep = [0]
    for i in range(1, len(edge)):
        if np.linalg.norm(edge[i] - edge[keep[-1]]) > 0.012:
            keep.append(i)
    loop = edge[keep] + (0, 0, thick / 2)
    loop = np.r_[loop, loop[:1]]
    hem = tube(loop, rim, 6, caps=False, up=(0, 0, 1), mat=rim_mat, color=rim_color)
    flat_uv(hem)
    return front, back, hem


SHIELD_UV = (0.0, 0.0, 0.4, 0.4)  # of the livery image: left, low, width, height


def kite_shield():
    H = 0.86

    def outline(t):
        y = 0.36 - H * t
        half = 0.275 * (1 - ease((t - 0.18) / 0.95) ** 1.35) if t > 0.18 else 0.275 * (0.88 + 0.12 * ease(t / 0.18))
        return y - 0.0, max(half, 0.012)

    def uv(p):
        return np.array([0.01 + 0.38 * (p[0] / 0.56 + 0.5), 0.01 + 0.38 * ((p[1] + 0.5) / 0.86)])

    front, back, hem = curved_board(outline, 0.42, 0.012, uv, rows=16)
    # The top edge arches.
    for p in (front, back, hem):
        top = ease((p.v[:, 1] - 0.2) / 0.16)
        p.v[:, 1] += top * 0.03 * (1 - (p.v[:, 0] / 0.275) ** 2)
    straps = [ribbon([(-0.13, y, 0.05), (-0.07, y, 0.052), (0.0, y, 0.062), (0.07, y, 0.052), (0.13, y, 0.05)], 0.032, (0, 0, 1), 0.005, mat="leather", color=DARK_BROWN) for y in (-0.03, 0.1)]
    pad = box((0.075, 0.095, 0.008), (0, 0.035, 0.022), mat="leather", color=TAN)
    nails = []
    for x, y in ((-0.13, -0.03), (0.13, -0.03), (-0.13, 0.1), (0.13, 0.1)):
        nails.append((np.array([x, y, x * x * 1.68 - 0.001]), np.array([0, 0, -1.0])))
    return [front, back, merge(hem, *straps, pad), rivets(nails, 0.006)]


def round_shield(radius=0.33, trim=GOLD):
    n, k = 28, 7
    rows = []
    for i in range(k):
        r = max(radius * i / (k - 1), 0.001)
        a = np.arange(n) / n * TAU
        rows.append(np.c_[np.sin(a) * r, np.cos(a) * r, np.full(n, 0.075 * (r / radius) ** 2)])
    front = grid(rows, closed=True, mat="livery")
    front.uv = [np.c_[0.2 + front.v[f][:, 0] / radius * 0.19, 0.2 + front.v[f][:, 1] / radius * 0.19] for f in front.f]
    if front.normals()[n * 3] @ (0, 0, -1) < 0:
        front.flip()
    back = front.copy()
    back.v = back.v + (0, 0, 0.011)
    back.flip()
    back.mat, back.color = "leather", np.tile(TAN, (len(back.v), 1))
    back.uv = [back.v[f][:, :2] for f in back.f]
    a = np.linspace(0, TAU, 33)
    hem = flat_uv(tube(np.c_[np.sin(a) * radius, np.cos(a) * radius, np.full(33, 0.081)], 0.0085, 6, caps=False, up=(0, 0, 1), mat="steel", color=trim))
    boss = []
    for r, x, y in [(0.062, 0, 0)] + [(0.022, 0.15 * math.sin(q), 0.15 * math.cos(q)) for q in np.arange(4) / 4 * TAU + TAU / 8]:
        z = 0.075 * (x * x + y * y) / radius**2
        prof = [(r * 1.25, 0.0), (r * 1.2, 0.005), (r, 0.008), (r * 0.85, 0.024 * r / 0.062 + 0.006), (r * 0.5, 0.043 * r / 0.062 + 0.004), (0.001, 0.05 * r / 0.062 + 0.004)]
        q = lathe(prof, 14, mat="steel", color=trim if r < 0.05 else IRON)
        q.v = np.c_[q.v[:, 0] + x, q.v[:, 2] + y, z - q.v[:, 1]]
        m = q.v.mean(0)
        if q.normals()[-1] @ (0, 0, -1) < 0:
            q.flip()
        boss.append(q)
    straps = [ribbon([(-0.12, y, 0.045), (-0.06, y, 0.052), (0.0, y, 0.062), (0.06, y, 0.052), (0.12, y, 0.045)], 0.03, (0, 0, 1), 0.005, mat="leather", color=DARK_BROWN) for y in (-0.03, 0.09)]
    return [front, merge(back, *straps), merge(hem, *[flat_uv(b) for b in boss])]


def composite_bow():
    """A recurved horn bow; the limbs beyond the grip belong to their own joints so they bend."""
    out = []
    for s, joint in ((1, "limb.u"), (-1, "limb.l")):
        t = np.linspace(0, 1, 12)
        # Out from the grip, away from the archer, and the ears curling forward again.
        y = 0.1 + 0.52 * np.sin(t * 1.45) / math.sin(1.45)
        z = -0.055 + 0.2 * ease(t * 1.15) - 0.05 * ease((t - 0.62) / 0.38)
        w = 0.0185 * (1 - 0.55 * t)
        limb = tube(np.c_[0 * t, s * y, z], w, 8, flat=0.42, up=(0, 0, 1), mat="leather", color=srgb(0x6B3A20))
        cylinder_uv(limb)
        limb.joint = joint
        out.append(limb)
        for a in (0.12, 0.6, 0.9):
            i = int(a * 11)
            b = tube(np.c_[0 * t[i:i + 2], s * y[i:i + 2], z[i:i + 2]], w[i] * 1.1, 8, flat=0.5, up=(0, 0, 1), mat="leather", color=srgb(0xC9A14E))
            cylinder_uv(b)
            b.joint = joint
            out.append(b)
    t = np.linspace(-1, 1, 7)
    handle = tube(np.c_[0 * t, t * 0.105, -0.03 - 0.025 * t**2], 0.0165 + 0.003 * (1 - t**2), 8, flat=0.8, up=(0, 0, 1), mat="leather", color=DARK_BROWN)
    cylinder_uv(handle)
    handle.joint = "bow"
    return out + [handle]


BOW_TIP = np.array([0, 0.61, 0.095])


def arrow(length=0.74, fletch=srgb(0xEFE8DA), bolt=False):
    """The point toward -z, the nock at the origin."""
    r = 0.0055 if bolt else 0.0038
    shaft = tube([(0, 0, 0), (0, 0, -length / 2), (0, 0, -length)], r, 6, mat="wood", color=srgb(0xD8B98A))
    cylinder_uv(shaft, (0, 0, 1))
    head = tube([(0, 0, -length + 0.01), (0, 0, -length - 0.02), (0, 0, -length - 0.055)], [r * 1.2, r * 1.9, 0.0004], 4, mat="steel", color=IRON)
    flat_uv(head)
    vanes = []
    for a in (0, TAU / 3, 2 * TAU / 3):
        d = np.array([math.sin(a), math.cos(a), 0])
        q = np.array([[0, 0, -0.02], d * 0.012 + (0, 0, -0.022), d * 0.012 + (0, 0, -0.09), [0, 0, -0.12]])
        side = np.cross(d, (0, 0, 1)) * 0.0006
        vanes.append(Piece(np.r_[q + side, q - side], [[0, 1, 2, 3], [7, 6, 5, 4]], mat="cloth", color=fletch))
    return [shaft, head, flat_uv(merge(*vanes))]


def crossbow():
    stock = box((0.017, 0.021, 0.36), (0, -0.012, -0.12), mat="wood", color=srgb(0xA27A4C), sharp=25)
    butt = box((0.019, 0.03, 0.07), (0, -0.02, 0.24), mat="wood", color=srgb(0xA27A4C), sharp=25)
    for p in (stock, butt):
        p.uv = [np.c_[u[:, 0], u[:, 1]][:, ::-1] for u in p.uv]
    nut = flat_uv(lathe([(0.001, -0.012), (0.0125, -0.012), (0.0125, 0.012), (0.001, 0.012)], 10, mat="steel", color=BRASS).moved([[0, 1, 0], [1, 0, 0], [0, 0, 1]], (0, 0.013, -0.02)))
    out = [stock, butt, nut]
    tiller = flat_uv(tube([(0, -0.035, -0.02), (0, -0.05, 0.06), (0, -0.045, 0.16)], 0.005, 6, mat="steel", color=DARK_IRON))
    stirrup = flat_uv(tube([(0.0, 0.03, -0.485), (0.0, 0.055, -0.52), (0.0, 0.045, -0.56), (0, 0, -0.575), (0, -0.045, -0.56), (0, -0.055, -0.52), (0, -0.03, -0.485)], 0.0045, 6, up=(1, 0, 0), mat="steel", color=DARK_IRON))
    lash = cylinder_uv(tube([(0, -0.034, -0.44), (0, 0.022, -0.44)], 0.024, 8, flat=1.3, up=(0, 0, 1), mat="leather", color=DARK_BROWN))
    out += [tiller, stirrup, lash]
    for p in out:
        p.joint = "bow"
    for s, joint in ((1, "limb.u"), (-1, "limb.l")):
        t = np.linspace(0, 1, 9)
        x = s * (0.02 + 0.34 * t)
        z = -0.44 + 0.1 * t**1.7
        limb = tube(np.c_[x, 0 * t, z], 0.016 * (1 - 0.5 * t), 8, flat=0.55, up=(0, 0, 1), mat="leather", color=srgb(0x7C4A28))
        flat_uv(limb)
        limb.joint = joint
        out.append(limb)
    return out


CROSSBOW_TIP = np.array([0.36, 0.0, -0.34])


def quiver(t, bolts=False, color=BROWN):
    """On the right hip for bolts, behind the right shoulder for arrows."""
    if bolts:
        a, b, r = np.array([0.215, 0.99, 0.0]), np.array([0.25, 0.7, 0.06]), 0.045
    else:
        a, b, r = np.array([0.165, 1.44, 0.185]), np.array([-0.06, 0.94, 0.2]), 0.055
    d = (b - a) / np.linalg.norm(b - a)
    k = np.linspace(0, 1, 7)
    case = tube(a + np.outer(k, b - a), r * (1.08 - 0.25 * k), 12, flat=0.72, up=(0, 0, 1), mat="leather", color=color)
    cylinder_uv(case, -d, a)
    trims = [cylinder_uv(tube([a + d * x, a + d * (x + 0.025)], r * (1.14 - 0.25 * x), 12, flat=0.74, up=(0, 0, 1), mat="leather", color=np.asarray(color) * 0.6), -d, a) for x in (0.0, 0.22)]
    rnd = np.random.default_rng(5)
    shafts, vanes = [], []
    for i in range(9):
        o = (rnd.random(3) - 0.5) * r * 1.15
        o -= d * (o @ d)
        up = 0.075 + rnd.random() * 0.03
        shafts.append(cylinder_uv(tube([a + o + d * 0.05, a + o - d * up], 0.0042, 5, mat="wood", color=srgb(0xD8B98A)), d, a))
        side = np.cross(d, rnd.random(3))
        side /= np.linalg.norm(side)
        for s in (side, np.cross(d, side)):
            q = np.array([a + o - d * (up - 0.07) + s * 0.001, a + o - d * (up - 0.055) + s * 0.012, a + o - d * (up - 0.005) + s * 0.012, a + o - d * up])
            m = np.array([a + o - d * (up - 0.07), a + o - d * (up - 0.055) - s * 0.012, a + o - d * (up - 0.005) - s * 0.012, a + o - d * up])
            e = np.cross(s, d) * 0.0006
            for z in (q, m):
                vanes.append(Piece(np.r_[z + e, z - e], [[0, 1, 2, 3], [7, 6, 5, 4]], mat="cloth", color=srgb(0xE9DFCB) if i % 3 else srgb(0xA33A28)))
    out = [merge(case, *trims), merge(*shafts), flat_uv(merge(*vanes))]
    w = t.bone("pelvis") * 0.8 + t.bone("thigh.r") * 0.2 if bolts else t.bone("chest")
    for p in out:
        p.w = np.tile(w, (len(p.v), 1))
    if not bolts:
        # The strap across the chest.
        path = []
        for q in np.linspace(0, TAU, 36):
            dirn = np.array([math.sin(q), 0, -math.cos(q)])
            y = 1.23 + 0.17 * math.sin(q) * 1.0
            r_ = t.under.ray((0, y, 0.0), dirn, 0.6) or 0.12
            path.append(np.array([0, y, 0]) + dirn * (min(r_, 0.2) + 0.006))
        path = np.array(path)
        strap = grid([path - UP * 0.013, path + UP * 0.013], closed=False, mat="leather", color=np.asarray(color) * 0.7)
        strap = thicken(orient_out(strap), 0.004)
        cylinder_uv(strap)
        strap.w = t.dressed.weights(strap.v, 8)
        out[0] = merge(out[0], strap)
    return out


def oval(p, centre, half, mid, tall, trim=None, open_top=False):
    """Cuts a clean opening for the face: `half` degrees wide and `tall` high about `mid`. The
    edge's vertices are drawn onto the oval, and `trim` binds it with (material, colour)."""
    c = np.asarray(centre)

    def flat(x):
        a = np.degrees(np.arctan2(x[..., 0] - c[0], -(x[..., 2] - c[2])))
        return np.stack([a / half, (x[..., 1] - mid) / tall], -1)

    def shut(x):
        q = flat(x)
        if open_top and q[1] > 0:
            return abs(q[0]) > 1
        return np.hypot(*q) > 1 or x[2] > c[2]

    before = p.border()
    old = {tuple(np.round(x, 6)) for x in p.v[before]}
    p = p.where(shut)
    edge = p.border() & np.array([tuple(np.round(x, 6)) not in old for x in p.v])
    ids = np.nonzero(edge)[0]
    q = flat(p.v[ids])
    k = np.where(open_top & (q[:, 1] > 0), np.abs(q[:, 0]), np.hypot(q[:, 0], q[:, 1]))[:, None]
    to = np.where((open_top & (q[:, 1] > 0))[:, None], np.c_[q[:, :1] / k, q[:, 1:]], q / k)
    r = np.hypot(p.v[ids, 0] - c[0], p.v[ids, 2] - c[2])
    a = np.radians(to[:, 0] * half)
    p.v[ids] = np.c_[c[0] + np.sin(a) * r, mid + to[:, 1] * tall, c[2] - np.cos(a) * r]
    out = [p]
    if trim and len(ids) > 4:
        order = np.argsort(np.arctan2(to[:, 0], to[:, 1]))
        if open_top:
            order = np.argsort(np.where(to[:, 1] > 0, np.sign(to[:, 0]) * (2 + to[:, 1]), to[:, 0]))
        loop = p.v[ids][order]
        if not open_top:
            loop = np.r_[loop, loop[:1]]
        w = p.w[ids][order] if p.w is not None else None
        t = tube(loop, 0.0036, 6, caps=False, mat=trim[0], color=trim[1])
        flat_uv(t)
        if w is not None:
            t.w = np.repeat(np.r_[w, w[:1]] if not open_top else w, 6, axis=0)
        out.append(t)
    return out


# --- Arms carried apart from any class, for the combat greybox -------------------------------------


def mace(length=0.7):
    """A flanged iron head on a short haft."""
    haft = cylinder_uv(tube([(0, -0.14, 0), (0, 0.2, 0), (0, length - 0.03, 0)], [0.0135, 0.0125, 0.0115], 8, up=(0, 0, 1), mat="wood", color=srgb(0x8A5E38)))
    y = length - 0.075
    core = lathe([(0.012, y - 0.075), (0.02, y - 0.06), (0.021, y + 0.05), (0.013, y + 0.066), (0.004, y + 0.075)], 10, mat="steel", color=IRON)
    flanges = []
    for k in range(6):
        a = k / 6 * TAU
        out, side = np.array([math.sin(a), 0, math.cos(a)]), np.array([math.cos(a), 0, -math.sin(a)])
        shape = [(0.016, -0.058), (0.046, -0.02), (0.05, 0.012), (0.034, 0.04), (0.016, 0.05)]
        front = [out * r + UP * (y + h) + side * 0.0045 * (1 - r * 9) for r, h in shape]
        back = [out * r + UP * (y + h) - side * 0.0045 * (1 - r * 9) for r, h in shape]
        n = len(shape)
        f = [list(range(n)), list(range(2 * n - 1, n - 1, -1))] + [[i, n + i, n + i + 1, i + 1] for i in range(n - 1)]
        flanges.append(orient(Piece(front + back, f, mat="steel", color=IRON, sharp=25)))
    ring_ = lathe([(0.013, 0.11), (0.0165, 0.114), (0.0165, 0.128), (0.013, 0.132)], 8, mat="steel", color=BRASS)
    return [flat_uv(merge(core, *flanges, ring_, pommel(-0.145, 0.017, IRON, 0.9))), haft, grip(-0.12, 0.1, 0.0145)]


def hand_axe(length=0.7):
    haft = cylinder_uv(tube([(0, -0.16, 0), (0, length * 0.5, 0), (0, length + 0.02, 0)], 0.013, 8, flat=0.75, up=(0, 0, 1), mat="wood", color=srgb(0xA87E50)))
    y = length - 0.075
    o = np.array([(-0.016, 0.034), (0.026, 0.028), (0.075, 0.058), (0.112, 0.082), (0.124, 0.03), (0.124, -0.03), (0.112, -0.082), (0.07, -0.05), (0.026, -0.028), (-0.016, -0.034)])
    z = np.interp(o[:, 0], [-0.016, 0.03, 0.1, 0.124], [0.014, 0.01, 0.003, 0.0004])
    n = len(o)
    v = np.r_[np.c_[o[:, 0], y + o[:, 1], z], np.c_[o[:, 0], y + o[:, 1], -z]]
    pairs = [(0, 1, 8, 9), (1, 2, 7, 8), (2, 3, 4), (2, 4, 5, 7), (5, 6, 7)]
    f = [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)] + [list(q) for q in pairs] + [[n + i for i in q[::-1]] for q in pairs]
    head = flat_uv(orient(Piece(v, f, mat="steel", color=IRON, sharp=30)))
    return [head, haft, grip(-0.14, 0.09, 0.0145)]


def glaive(length=1.35, butt=-0.75):
    """A long single edge on a pole."""
    h = length * 0.66
    shaft = cylinder_uv(tube([(0, butt, 0), (0, 0, 0), (0, h, 0)], [0.0155, 0.0155, 0.0145], 8, up=(0, 0, 1), mat="wood", color=srgb(0x9A7044)))
    rows = []
    for i in range(13):
        t = i / 12
        y = h + (length - h) * t
        front = 0.012 + 0.05 * math.sin(min(t * 1.25, 1) * math.pi * 0.62) * (1 - ease((t - 0.72) / 0.28)) + 0.012 * t
        back = -0.014 + 0.032 * ease(t)
        z = 0.0042 * (1 - 0.6 * t)
        rows.append(np.array([[back, y, z], [(front + back) / 2, y, z], [front, y, 0.0003], [(front + back) / 2, y, -z], [back, y, -z]]))
    edge = flat_uv(orient(grid(rows, closed=True, mat="steel", color=IRON, sharp=20)))
    socket = flat_uv(lathe([(0.0165, h - 0.13), (0.019, h - 0.12), (0.018, h + 0.0), (0.012, h + 0.03)], 8, mat="steel", color=DARK_IRON))
    foot = flat_uv(lathe([(0.004, butt - 0.04), (0.014, butt), (0.017, butt + 0.03)], 8, mat="steel", color=DARK_IRON))
    return [merge(edge, socket, foot), shaft, grip(-0.1, 0.12, 0.0168)]


def staff(length=1.0, butt=-0.85):
    pole = cylinder_uv(tube(np.c_[np.zeros(9), np.linspace(butt, length, 9), np.zeros(9)], 0.0165 + 0.0012 * np.cos(np.arange(9) * 2.1), 9, up=(0, 0, 1), mat="wood", color=srgb(0xB58A54)))
    caps = [flat_uv(lathe([(0.0175, y), (0.0195, y + 0.004), (0.0195, y + 0.045), (0.0175, y + 0.049)], 9, mat="steel", color=DARK_IRON)) for y in (butt + 0.01, length - 0.06)]
    return [merge(*caps), pole, grip(-0.2, 0.2, 0.0185, BROWN)]


ARMS = {
    "sword": arming_sword,
    "great-sword": great_sword,
    "long-axe": axe,
    "spear": lambda: spear(1.55),
    "short-spear": lambda: spear(1.25, -0.7),
    "lance": lambda: spear(2.6, -0.62, srgb(0xB68C58), pennon=srgb(0xF2ECDC)),
    "dagger": dagger,
    "falchion": falchion,
    "sabre": sabre,
    "mace": mace,
    "hand-axe": hand_axe,
    "glaive": glaive,
    "staff": staff,
}
