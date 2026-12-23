"""The body every soldier is dressed on, and the game's own skeleton.

The surface is MakeHuman's CC0 base mesh shaped by a few of its CC0 targets; the skeleton is
Crusader's: joints sit on the body's landmarks, every joint's rest rotation is the identity
(rest axes are the model's: x right, y up, -z forward, metres, feet at the origin), so a pose
is one world rotation and position per joint. `crusader-figure` reads the joints from
skeleton.json, which this module writes.
"""

import json
import os

import numpy as np

CACHE = os.environ.get(
    "CRUSADER_ART_CACHE",
    os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "crusader-art"),
)

FINGERS = ["thumb", "index", "middle", "ring", "little"]


def _skeleton():
    """(name, parent, landmark) for every joint, parents first."""
    j = [
        ("pelvis", None, "pelvis"),
        ("belly", "pelvis", "spine-4"),
        ("ribs", "belly", "spine-3"),
        ("chest", "ribs", "spine-1"),
        ("neck", "chest", "neck"),
        ("head", "neck", "head"),
    ]
    for side, s in (("r", "r"), ("l", "l")):
        j += [
            (f"clavicle.{side}", "chest", f"{s}-clavicle"),
            # Shoulder and forearm keep the swing; upperarm and wrist carry the twist.
            (f"shoulder.{side}", f"clavicle.{side}", f"{s}-shoulder"),
            (f"upperarm.{side}", f"shoulder.{side}", f"{s}-shoulder"),
            (f"forearm.{side}", f"upperarm.{side}", f"{s}-elbow"),
            (f"wrist.{side}", f"forearm.{side}", f"{s}-hand"),
            (f"hand.{side}", f"forearm.{side}", f"{s}-hand"),
        ]
        for i, f in enumerate(FINGERS):
            up = f"hand.{side}"
            for k in range(1, 4):
                j.append((f"{f}{k}.{side}", up, f"{s}-finger-{i + 1}-{k}"))
                up = f"{f}{k}.{side}"
        j += [
            (f"thigh.{side}", "pelvis", f"{s}-upper-leg"),
            (f"shin.{side}", f"thigh.{side}", f"{s}-knee"),
            (f"foot.{side}", f"shin.{side}", f"{s}-ankle"),
            (f"toe.{side}", f"foot.{side}", f"{s}-foot-1"),
        ]
    return j


# Falls of cloth from the waist, none of them where a coat is slit.
SKIRTS = ["fr", "rf", "rb", "br", "bl", "lb", "lf", "fl"]
SKIRT_AZIMUTH = {s: 22.5 + 45 * i for i, s in enumerate(SKIRTS)}  # degrees from -z over +x
# The heights of their joints, and how far out the fallen coats hang there on each side.
SKIRT_NODES = (1.0, 0.8, 0.6)
SKIRT_OUT = {"f": (0.174, 0.18, 0.185), "r": (0.192, 0.23, 0.252), "b": (0.167, 0.192, 0.21), "c": (0.121, 0.137, 0.146)}
SKIRT_SIDE = dict(zip(SKIRTS, "frbccbrf"))
CAPES = ["r", "c", "l"]
HELD = ["weapon", "shield", "bow", "limb.u", "limb.l", "string", "arrow"]


class Body:
    def __init__(self, targets):
        path = lambda n: os.path.join(CACHE, "mh", n)
        verts, uvs, self.groups = [], [], {}
        faces, face_uvs = [], []
        group = None
        for line in open(path("base.obj")):
            p = line.split()
            if not p:
                continue
            if p[0] == "v":
                verts.append([float(x) for x in p[1:4]])
            elif p[0] == "vt":
                uvs.append([float(x) for x in p[1:3]])
            elif p[0] == "g":
                group = p[1]
            elif p[0] == "f":
                c = [t.split("/") for t in p[1:]]
                self.groups.setdefault(group, []).append(len(faces))
                faces.append([int(t[0]) - 1 for t in c])
                face_uvs.append([int(t[1]) - 1 if len(t) > 1 and t[1] else 0 for t in c])
        v = np.array(verts)
        for name, amount in targets:
            for line in open(path(name + ".target")):
                if line[0] == "#" or not line.strip():
                    continue
                p = line.split()
                v[int(p[0])] += amount * np.array([float(x) for x in p[1:4]])
        self.faces, self.face_uvs, self.uvs = faces, face_uvs, np.array(uvs)

        def group_verts(g):
            return sorted({i for f in self.groups[g] for i in faces[f]})

        ground = v[group_verts("joint-ground")].mean(0)[1]
        # Decimetres facing +z to metres facing -z.
        v = (v - [0, ground, 0]) * [-0.1, 0.1, -0.1]
        # The hips' centre is the origin, so a soldier turns about his own axis.
        v[:, 2] -= v[group_verts("joint-pelvis")].mean(0)[2]
        self.v = v
        self.landmarks = {
            g[6:]: v[group_verts(g)].mean(0) for g in self.groups if g.startswith("joint-")
        }
        self._joints()
        self._weights(path("default_weights.mhw"))

    def _joints(self):
        self.names, self.parents, rest = [], [], []
        index = {}

        def add(name, parent, at):
            index[name] = len(self.names)
            self.names.append(name)
            self.parents.append(-1 if parent is None else index[parent])
            rest.append(np.asarray(at, float))

        for name, parent, mark in _skeleton():
            add(name, parent, self.landmarks[mark])
        for s in SKIRTS:
            a = np.radians(SKIRT_AZIMUTH[s])
            out = np.array([np.sin(a), 0, -np.cos(a)])
            up = "pelvis"
            for k, (y, r) in enumerate(zip(SKIRT_NODES, SKIRT_OUT[SKIRT_SIDE[s]])):
                add(f"skirt{k + 1}.{s}", up, out * r + [0, y, 0])
                up = f"skirt{k + 1}.{s}"
        chest = rest[index["chest"]]
        for s, x in zip(CAPES, (0.17, 0.0, -0.17)):
            up = "chest"
            for k, y in enumerate((1.36, 0.98, 0.6)):
                add(f"cape{k + 1}.{s}", up, [x, y, 0.15 + 0.02 * k])
                up = f"cape{k + 1}.{s}"
        hand_r, hand_l = self.grip("r"), self.grip("l")
        add("weapon", "hand.r", hand_r)
        add("shield", "forearm.l", hand_l)
        add("bow", "hand.l", hand_l)
        add("limb.u", "bow", hand_l + [0, 0.12, 0])
        add("limb.l", "bow", hand_l - [0, 0.12, 0])
        add("string", "bow", hand_l)
        add("arrow", "bow", hand_l)
        self.rest = np.array(rest)
        self.index = index

    def grip(self, side):
        """Where a fist closes: between the knuckles and the finger tips."""
        m = self.landmarks
        knuckle = (m[f"{side}-finger-2-1"] + m[f"{side}-finger-4-1"]) / 2
        wrist = m[f"{side}-hand"]
        return wrist + (knuckle - wrist) * 0.92

    def _weights(self, path):
        data = json.load(open(path))["weights"]
        w = np.zeros((len(self.v), len(self.names)))

        def target(bone):
            base, _, side = bone.partition(".")
            side = "." + side.lower() if side else ""
            if base in ("root", "pelvis", "special04", "special05"):
                return {"pelvis": 1}
            if base in ("spine05",):
                return {"pelvis": 0.5, "belly": 0.5}
            if base == "spine04":
                return {"belly": 1}
            if base == "spine03":
                return {"ribs": 1}
            if base == "spine02":
                return {"ribs": 0.35, "chest": 0.65}
            if base in ("spine01", "breast"):
                return {"chest": 1}
            if base in ("clavicle", "shoulder01"):
                return {"clavicle" + side: 1}
            if base == "upperarm01":
                return {"shoulder" + side: 0.6, "upperarm" + side: 0.4}
            if base == "upperarm02":
                return {"upperarm" + side: 1}
            if base == "lowerarm01":
                return {"forearm" + side: 1}
            if base == "lowerarm02":
                return {"forearm" + side: 0.35, "wrist" + side: 0.65}
            if base == "wrist" or base.startswith("metacarpal"):
                return {"hand" + side: 1}
            if base.startswith("finger"):
                f, k = base[6:].split("-")
                return {f"{FINGERS[int(f) - 1]}{k}{side}": 1}
            if base.startswith("upperleg"):
                return {"thigh" + side: 1}
            if base.startswith("lowerleg"):
                return {"shin" + side: 1}
            if base == "foot":
                return {"foot" + side: 1}
            if base.startswith("toe"):
                return {"toe" + side: 1}
            if base in ("neck01", "neck02"):
                return {"neck": 1}
            if base == "neck03":
                return {"neck": 0.5, "head": 0.5}
            return {"head": 1}

        for bone, pairs in data.items():
            for name, share in target(bone).items():
                j = self.index[name]
                for i, x in pairs:
                    w[i, j] += x * share
        total = w.sum(1, keepdims=True)
        w[total[:, 0] == 0, 0] = 1
        self.w = w / np.maximum(w.sum(1, keepdims=True), 1e-9)

    def save(self, path):
        info = {
            "about": "Crusader's skeleton: joints in the model's rest pose. Written by art/figures/build.py.",
            "joints": [
                {"name": n, "parent": p, "rest": [round(float(x), 5) for x in r]}
                for n, p, r in zip(self.names, self.parents, self.rest)
            ],
        }
        json.dump(info, open(path, "w"), indent=1)


def man():
    return Body(
        [
            ("caucasian-male-young", 1.0),
            ("universal-male-young-maxmuscle-averageweight", 0.55),
            ("male-young-maxmuscle-averageweight-idealproportions", 0.35),
        ]
    )


if __name__ == "__main__":
    b = man()
    print(len(b.names), "joints; height", b.v[b.faces[b.groups["body"][0]][0]], b.v[:13380, 1].max())
    for n, r in zip(b.names, b.rest):
        print(f"{n:14}", r.round(3))
