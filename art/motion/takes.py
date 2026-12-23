"""Reads recorded motion: the CMU database's BVH files and the CC0 Universal Animation Libraries' GLBs.

Every take becomes the same few landmarks and turns a frame, in the game's own axes (x right,
y up, -z forward, metres), whatever skeleton it was recorded on. A turn is measured from that
skeleton's own T-pose, so it can be put on any other.
"""

import json
import os
import re
import struct

import numpy as np

CACHE = os.path.join(
    os.environ.get("CRUSADER_ART_CACHE", os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "crusader-art")),
    "motion",
)
CMU_UNIT = 0.056444
SPOTS = ["pelvis", "chest", "neck", "head", "shoulder.r", "elbow.r", "wrist.r", "shoulder.l", "elbow.l", "wrist.l",
         "hip.r", "knee.r", "ankle.r", "toe.r", "hip.l", "knee.l", "ankle.l", "toe.l"]
TURNS = ["pelvis", "chest", "head"]


def bvh_names():
    n = {"pelvis": "Hips", "chest": "Spine1", "neck": "Neck", "head": "Head"}
    for s, S in (("r", "Right"), ("l", "Left")):
        n.update({f"shoulder.{s}": f"{S}Arm", f"elbow.{s}": f"{S}ForeArm", f"wrist.{s}": f"{S}Hand",
                  f"hip.{s}": f"{S}UpLeg", f"knee.{s}": f"{S}Leg", f"ankle.{s}": f"{S}Foot", f"toe.{s}": f"{S}ToeBase"})
    return n


def glb_names():
    n = {"pelvis": "pelvis", "chest": "spine_03", "neck": "neck_01", "head": "Head"}
    for s in "rl":
        n.update({f"shoulder.{s}": f"upperarm_{s}", f"elbow.{s}": f"lowerarm_{s}", f"wrist.{s}": f"hand_{s}",
                  f"hip.{s}": f"thigh_{s}", f"knee.{s}": f"calf_{s}", f"ankle.{s}": f"foot_{s}", f"toe.{s}": f"ball_{s}"})
    return n


def quat(m):
    """Rotation matrices (..., 3, 3) to quaternions x, y, z, w, turning no more than they must from one to the next."""
    from scipy.spatial.transform import Rotation

    q = Rotation.from_matrix(m.reshape(-1, 3, 3)).as_quat().reshape(*m.shape[:-2], 4)
    for i in range(1, len(q)):
        if (q[i] * q[i - 1]).sum() < 0:
            q[i] = -q[i]
    return q


class Take:
    """`at[spot]` (frames, 3) and `turn[part]` (frames, 3, 3) at `fps`."""

    def __init__(self, at, turn, fps, rest):
        self.at, self.turn, self.fps, self.rest = at, turn, fps, rest
        size = lambda a, b: np.linalg.norm(rest[a] - rest[b])
        self.leg = size("hip.r", "knee.r") + size("knee.r", "ankle.r")
        # Standing, the ankle is this far over the ball of the foot, and the foot this steep.
        sole = rest["ankle.r"] - rest["toe.r"]
        self.heel, self.steep = sole[1], np.arcsin(sole[1] / np.linalg.norm(sole))
        self.n = len(at["pelvis"])

    def resample(self, times):
        """The take at these seconds."""
        from scipy.spatial.transform import Rotation, Slerp

        t = np.arange(self.n) / self.fps
        x = np.clip(times, 0, t[-1])
        at = {k: np.stack([np.interp(x, t, v[:, i]) for i in range(3)], 1) for k, v in self.at.items()}
        turn = {k: Slerp(t, Rotation.from_matrix(v))(x).as_matrix() for k, v in self.turn.items()}
        return Take(at, turn, None, self.rest)


FLIP = np.diag([-1.0, 1.0, -1.0])  # recordings face +z with their left at +x


def bvh(name):
    text = open(os.path.join(CACHE, name + ".bvh")).read()
    head, _, tail = text.partition("MOTION")
    names, parents, offsets, channels, stack = [], [], [], [], []
    end = False
    for line in head.splitlines():
        p = line.split()
        if not p:
            continue
        if p[0] in ("ROOT", "JOINT"):
            names.append(p[1])
            parents.append(stack[-1] if stack else -1)
            end = False
        elif p[0] == "End":
            end = True
        elif p[0] == "{":
            stack.append(-2 if end else len(names) - 1)
        elif p[0] == "}":
            stack.pop()
            end = False
        elif p[0] == "OFFSET" and not end:
            offsets.append([float(x) for x in p[1:4]])
        elif p[0] == "CHANNELS":
            channels.append(p[2:])
    rows = tail.split("\n")
    dt = float(re.search(r"Frame Time:\s*([\d.]+)", tail).group(1))
    data = np.array([[float(x) for x in r.split()] for r in rows if r.strip() and r.strip()[0] in "-0123456789"])
    F = len(data)
    pos, rot = np.zeros((F, len(names), 3)), np.zeros((F, len(names), 3, 3))
    c = 0
    for j, ch in enumerate(channels):
        local, shift = np.tile(np.eye(3), (F, 1, 1)), np.tile(np.array(offsets[j]), (F, 1))
        for k in ch:
            v = data[:, c]
            c += 1
            if k.endswith("position"):
                axis = "XYZ".index(k[0])
                shift[:, axis] = v if parents[j] < 0 else shift[:, axis] + v
            else:
                a, axis = np.radians(v), "XYZ".index(k[0])
                m = np.tile(np.eye(3), (F, 1, 1))
                u, w = [(1, 2), (2, 0), (0, 1)][axis]
                m[:, u, u] = m[:, w, w] = np.cos(a)
                m[:, u, w], m[:, w, u] = -np.sin(a), np.sin(a)
                local = local @ m
        up = parents[j]
        if up < 0:
            pos[:, j], rot[:, j] = shift, local
        else:
            pos[:, j] = pos[:, up] + np.einsum("fij,fj->fi", rot[:, up], shift)
            rot[:, j] = rot[:, up] @ local
    pos *= CMU_UNIT
    # The first frame is a T-pose; turns count from it.
    rest = rot[0].copy()
    ix = {k: names.index(v) for k, v in bvh_names().items()}
    at = {k: pos[1:, j] @ FLIP for k, j in ix.items()}
    turn = {k: FLIP @ (rot[1:, ix[k]] @ rest[ix[k]].T) @ FLIP for k in TURNS}
    return Take(at, turn, 1 / dt, {k: pos[0, j] for k, j in ix.items()})


LIBRARY = {}


def library(clip):
    """A clip of the Universal Animation Libraries, by its name."""
    if not LIBRARY:
        for f in ("UAL1_Standard.glb", "UAL2_Standard.glb"):
            raw = open(os.path.join(CACHE, f), "rb").read()
            n = struct.unpack("<I", raw[12:16])[0]
            doc, blob = json.loads(raw[20:20 + n]), raw[28 + n:]
            for a in doc["animations"]:
                LIBRARY.setdefault(a["name"], (doc, blob, a))
    doc, blob, anim = LIBRARY[clip]

    def read(i):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        kind = {5126: "<f4", 5123: "<u2", 5121: "u1", 5122: "<i2", 5120: "i1"}[a["componentType"]]
        w = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
        x = np.frombuffer(blob, kind, a["count"] * w, v.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, w)
        return x / {"<i2": 32767, "i1": 127, "<u2": 65535, "u1": 255}.get(kind, 1) if a.get("normalized") else x

    from scipy.spatial.transform import Rotation

    nodes = doc["nodes"]
    up = {c: i for i, n in enumerate(nodes) for c in n.get("children", [])}
    tracks = {}
    for ch in anim["channels"]:
        s = anim["samplers"][ch["sampler"]]
        tracks[ch["target"]["node"], ch["target"]["path"]] = (read(s["input"])[:, 0], read(s["output"]))
    end = max(t[-1] for t, _ in tracks.values())
    fps = 60
    times = np.arange(int(end * fps) + 1) / fps
    F = len(times)
    memo = {}

    def world(i, rest):
        if (i, rest) in memo:
            return memo[i, rest]
        n = nodes[i]
        t = np.tile(n.get("translation", [0, 0, 0]), (F, 1)).astype(float)
        q = np.tile(n.get("rotation", [0, 0, 0, 1]), (F, 1)).astype(float)
        s = np.tile(n.get("scale", [1, 1, 1]), (F, 1)).astype(float)
        if not rest:
            if (i, "translation") in tracks:
                x, v = tracks[i, "translation"]
                t = np.stack([np.interp(times, x, v[:, k]) for k in range(3)], 1)
            if (i, "rotation") in tracks:
                x, v = tracks[i, "rotation"]
                v = v.astype(float).copy()
                for k in range(1, len(v)):
                    if (v[k] * v[k - 1]).sum() < 0:
                        v[k] *= -1
                q = np.stack([np.interp(times, x, v[:, k]) for k in range(4)], 1)
        m = np.tile(np.eye(4), (F, 1, 1))
        m[:, :3, :3] = Rotation.from_quat(q).as_matrix() * s[:, None, :]
        m[:, :3, 3] = t
        if i in up:
            m = world(up[i], rest) @ m
        memo[i, rest] = m
        return m

    ids = {n.get("name"): i for i, n in enumerate(nodes)}
    ix = {k: ids[v] for k, v in glb_names().items()}
    unit = lambda m: m / np.linalg.norm(m, axis=-2, keepdims=True)
    at = {k: world(i, False)[:, :3, 3] @ FLIP for k, i in ix.items()}
    turn = {k: FLIP @ (unit(world(ix[k], False)[:, :3, :3]) @ unit(world(ix[k], True)[:, :3, :3]).transpose(0, 2, 1)) @ FLIP for k in TURNS}
    rest = {k: world(i, True)[0, :3, 3] for k, i in ix.items()}
    return Take(at, turn, fps, rest)


def take(name):
    return bvh(name) if re.fullmatch(r"\d+_\d+", name) else library(name)
