"""Cuts the recordings in clips.json into what the game plays: python3 art/motion/build.py [--check DIR]

Writes crates/crusader-client/assets/figures/motion.bin: a JSON header and 16-bit numbers. A
frame says where hips, trunk, head, feet and hands are, from the man's place on the ground, on
Crusader's own skeleton; `crusader-melee` blends the clips, plants the feet and puts the hands
on what they hold. Run fetch.sh first.
"""

import json
import os
import struct
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from takes import quat, take

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../crates/crusader-client/assets/figures/motion.bin")
LEG, ARM = 0.871, 0.519  # the figure's, metres
ANKLE, BALL = 0.073, 0.009  # heights standing
SOLE = np.array([0.128, 0.064])  # from the ankle ahead and down to the ball
RATE = 30
SCALE = 8192  # units a metre, and of a quaternion's parts
FIELDS = 41


def yaw_of(m):
    f = m @ np.array([0, 0, -1.0])
    return np.unwrap(np.arctan2(-f[..., 0], -f[..., 2]))


def about_y(a):
    c, s, o, i = np.cos(a), np.sin(a), np.zeros_like(a), np.ones_like(a)
    return np.stack([c, o, s, o, i, o, -s, o, c], -1).reshape(*np.shape(a), 3, 3)


def upright(t):
    """Turns the chest so that its line runs from the hips to the shoulders, as ours does: a chest bone
    alone tells of a rounded back, not of where the shoulders are."""
    from scipy.spatial.transform import Rotation

    line = lambda at: (at["shoulder.r"] + at["shoulder.l"] - at["hip.r"] - at["hip.l"]) / 2
    was = line(t.rest) * [-1, 1, -1]
    now = t.turn["chest"] @ (was / np.linalg.norm(was))
    want = line(t.at)
    want /= np.linalg.norm(want, axis=1, keepdims=True)
    axis = np.cross(now, want)
    size = np.linalg.norm(axis, axis=1)
    angle = np.arctan2(size, (now * want).sum(1))
    t.turn["chest"] = Rotation.from_rotvec(axis / np.maximum(size, 1e-9)[:, None] * angle[:, None]).as_matrix() @ t.turn["chest"]


def bowed(m, share):
    """These turns with only a share of their lean, and all of their heading."""
    from scipy.spatial.transform import Rotation

    up = m @ np.array([0, 1.0, 0])
    axis = np.cross([0, 1.0, 0], up)
    size = np.linalg.norm(axis, axis=1)
    angle = np.arctan2(size, up[:, 1])
    lean = axis / np.maximum(size, 1e-9)[:, None] * angle[:, None]
    tilt = Rotation.from_rotvec(lean).as_matrix()
    return Rotation.from_rotvec(lean * share).as_matrix() @ tilt.transpose(0, 2, 1) @ m


def mirrored(t):
    """Left for right."""
    F = np.diag([-1.0, 1, 1])
    swap = lambda k: k[:-1] + {"r": "l", "l": "r"}[k[-1]] if k[-2] == "." else k
    t.at = {swap(k): v @ F for k, v in t.at.items()}
    t.turn = {k: F @ v @ F for k, v in t.turn.items()}
    return t


def standing(t):
    """The ground under this take and its toes' height on it."""
    ball = np.concatenate([t.at["toe.r"][:, 1], t.at["toe.l"][:, 1]])
    return np.percentile(ball, 4)


def contacts(t, fps, root):
    """How surely each foot is on the ground, a frame."""
    ground, out = standing(t), []
    for s in "rl":
        p = t.at[f"toe.{s}"]
        v = np.gradient(p + root, axis=0) * fps
        low = np.clip((0.075 - (p[:, 1] - ground)) / 0.035, 0, 1)
        still = np.clip((1.3 - np.linalg.norm(v[:, [0, 2]], axis=1)) / 0.7, 0, 1)
        out.append(low * still)
    return np.stack(out, 1)


def falls(down):
    """Frames where a foot comes down, on a loop."""
    on = down > 0.5
    return [i for i in range(len(on)) if on[i] and not on[i - 1]]


def cut(spec):
    t = take(spec["take"])
    fps = t.fps
    if spec.get("mirror"):
        mirrored(t)
    lo, hi = spec.get("from", 0.0), spec.get("to", (t.n - 1) / fps)
    n = int(round((hi - lo) * RATE)) + 1
    n = spec.get("frames", n)
    whole_ground = standing(t)
    loops = spec["kind"] == "loop"
    upright(t)
    x = np.linspace(lo, hi, n)
    # Footfalls are clearest at the recording's own pace.
    drift = np.outer(np.arange(t.n) / fps, [0, 0, -spec.get("treadmill", 0.0)])
    ground_on = contacts(t, fps, drift)
    seen = np.arange(t.n) / fps
    down = np.stack([np.interp(x, seen, ground_on[:, j]) for j in (0, 1)], 1)
    t = t.resample(x)
    k = LEG / t.leg
    for key in t.at:
        t.at[key] = (t.at[key] - [0, whole_ground, 0]) * k + [0, BALL, 0]
    for s in "rl":
        # The same foot in ours: on its ball, as steep as his was over standing flat.
        a, b = t.at[f"ankle.{s}"], t.at[f"toe.{s}"]
        d = a - b
        steep = np.arcsin(np.clip(d[:, 1] / np.linalg.norm(d, axis=1), -1, 1)) - t.steep + np.arctan2(SOLE[1], SOLE[0])
        level = d * [1, 0, 1]
        level /= np.maximum(np.linalg.norm(level, axis=1, keepdims=True), 1e-6)
        size = np.linalg.norm(SOLE)
        t.at[f"ankle.{s}"] = b + size * (level * np.cos(steep)[:, None] + np.outer(np.sin(steep), [0, 1, 0]))
    lift = ANKLE - BALL - t.heel * k
    for key in t.at:
        if key[:5] not in ("ankle", "toe.r", "toe.l"):
            t.at[key] = t.at[key] + [0, lift, 0]
    t.at["pelvis"] = (t.at["hip.r"] + t.at["hip.l"]) / 2 + [0, 0.006, 0]
    # The man faces one way: his mean heading, or a given one.
    heading = 0.0
    if "along" in spec:
        way = (t.at["pelvis"][-1] - t.at["pelvis"][0]) * [1, 0, 1]
        heading = np.arctan2(-way[0], -way[2]) - np.arctan2(-spec["along"][0], spec["along"][1])
    if spec.get("face") == "hips":
        heading = yaw_of(t.turn["pelvis"]).mean()
    back = about_y(np.array(-heading))
    for key in t.at:
        t.at[key] = t.at[key] @ back.T
    for key in t.turn:
        t.turn[key] = back @ t.turn[key]
    dt = (hi - lo) / (n - 1)
    pel = t.at["pelvis"]
    speed = np.zeros(3)
    if loops:
        speed = (pel[-1] - pel[0]) * [1, 0, 1] / (hi - lo)
        root = np.outer(np.arange(n) * dt, speed) + pel[0] * [1, 0, 1]
        root = root + (pel - root)[:-1].mean(0) * [1, 0, 1]
        # A run on the spot.
        speed = speed + [0, 0, -spec.get("treadmill", 0.0) * k]
    else:
        root = np.tile(pel[0] * [1, 0, 1], (n, 1))
    if np.linalg.norm(speed) < 0.2 and spec.get("centred", True):
        # A man stands where his head is: that is what a foe aims at.
        root = np.tile((t.at["neck"][0] * 0.4 + t.at["head"][0] * 0.6) * [1, 0, 1], (n, 1)) + [0, 0, 0.05]
    seconds = hi - lo
    if "shorten" in spec:
        # Shorter and quicker strides than an unburdened man's.
        way = speed / np.linalg.norm(speed)
        for key in ("ankle.r", "toe.r", "ankle.l", "toe.l", "knee.r", "knee.l"):
            gone = (t.at[key] - root) @ way
            t.at[key] = t.at[key] - np.outer(gone * (1 - spec["shorten"]), way)
        seconds *= spec["haste"]
        speed = speed * spec["shorten"] / spec["haste"]
    if np.linalg.norm(speed) < 0.2:
        speed = np.zeros(3)
    for key in t.at:
        t.at[key] = t.at[key] - root
    order = np.arange(n)
    if loops:
        # Close the loop, and begin it where the right foot comes down.
        m = n - 1
        w = np.arange(n)[:, None] / m - 0.5
        for key in t.at:
            t.at[key] = t.at[key] - w * (t.at[key][-1] - t.at[key][0])
        first = falls(down[:-1, 0])
        start = first[0] if first and np.linalg.norm(speed) > 0 else 0
        order = (np.arange(n) + start) % m
    # A blow drawn larger than a man in mail would swing it: less bend and less of a dive.
    if "lean" in spec:
        t.turn = {key: bowed(v, spec["lean"]) for key, v in t.turn.items()}
    if "low" in spec:
        y = t.at["pelvis"][:, 1]
        t.at["pelvis"][:, 1] = np.where(y < 0.88, 0.88 + (y - 0.88) * spec["low"], y)
    q = {key: quat(v[order]) for key, v in t.turn.items()}
    rows = []
    for i, f in enumerate(order):
        neck, chest = t.at["neck"][f], t.turn["chest"][f]
        row = [*t.at["pelvis"][f], *q["pelvis"][i], *q["chest"][i], *q["head"][i]]
        for s in "rl":
            a, b, kn, h = (t.at[f"{p}.{s}"][f] for p in ("ankle", "toe", "knee", "hip"))
            pole = kn - (h + a) / 2
            pole = pole / max(np.linalg.norm(pole), 1e-6)
            reach = np.linalg.norm(kn - h) + np.linalg.norm(a - kn)
            if np.linalg.norm(a - h) > 0.985 * reach:
                pole = 0.5 * pole + 0.5 * (t.turn["pelvis"][f] @ [0, 0.0, -1.0])
            row += [*a, *(b - a), *pole]
        for s in "rl":
            sh, w_ = t.at[f"shoulder.{s}"][f], t.at[f"wrist.{s}"][f]
            el = t.at[f"elbow.{s}"][f]
            arm = np.linalg.norm(el - sh) + np.linalg.norm(w_ - el)
            row += [*(chest.T @ (w_ - sh) * ARM / arm)]
        row += [*down[f]]
        rows.append(row)
    rows = np.array(rows)
    info = {
        "name": spec["name"], "kind": spec["kind"], "seconds": seconds, "frames": n,
        "speed": [round(float(speed[0]), 3), round(float(speed[2]), 3)],
    }
    if loops and np.linalg.norm(speed) > 0:
        info["fall"] = [(f[0] / (n - 1)) if (f := falls(rows[:-1, 39 + k])) else 0 for k in (0, 1)]
    if "legs" in spec:
        info["legs"] = spec["legs"]
    if "marks" in spec:
        info["marks"] = [round((m - lo) / (hi - lo), 4) for m in spec["marks"]]
    return info, rows


LEGS = [*range(0, 7), *range(15, 33), 39, 40]  # of a row: hips, feet and knees


def stages(info, rows, n):
    """A blow's rows evenly over its four stages."""
    s = np.linspace(0, 4, n)
    at = np.interp(s, range(5), info["marks"]) * (len(rows) - 1)
    return np.stack([np.interp(at, range(len(rows)), rows[:, k]) for k in range(rows.shape[1])], 1)


def main():
    clips = json.load(open(os.path.join(HERE, "clips.json")))["clips"]
    named = {c["name"]: c for c in clips}
    head, blob = [], bytearray()
    for c in clips:
        if "only" in c:
            continue
        info, rows = cut(c)
        if "feet" in c:
            # Another blow's footwork under this one's trunk and arms, stage by stage.
            n = 41
            under = stages(*cut(named[c["feet"]]), n)
            rows = stages(info, rows, n)
            for q in (3, 7, 11):
                rows[:, q:q + 4] *= np.where((rows[:, q:q + 4] * under[:, q:q + 4]).sum(1, keepdims=True) < 0, -1, 1)
            rows[:, LEGS] = under[:, LEGS]
            info.update(frames=n, marks=[0, 0.25, 0.5, 0.75, 1])
        assert rows.shape[1] == FIELDS, rows.shape
        assert np.abs(rows).max() * SCALE < 32767, (c["name"], np.abs(rows).max())
        info["at"] = len(blob) // 2
        blob += np.round(rows * SCALE).astype("<i2").tobytes()
        head.append(info)
        a, z = rows[0], rows[len(rows) // 2]
        print(f"{info['name']:9} {info['seconds']:.2f}s {info['frames']:3} frames speed {info['speed']} falls {np.round(info.get('fall', []), 2)} "
              f"pelvis {a[:3].round(2)} feet r{a[15:18].round(2)} l{a[24:27].round(2)} down {rows[:, 39].mean():.2f}/{rows[:, 40].mean():.2f}")
    text = json.dumps({"scale": SCALE, "fields": FIELDS, "clips": head}, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    open(OUT, "wb").write(struct.pack("<I", len(text)) + text + blob)
    print(os.path.getsize(OUT) // 1024, "KB")


if __name__ == "__main__":
    main()
