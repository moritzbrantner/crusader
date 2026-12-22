"""Meshes cut at their creases and seams into vertices a GPU can draw."""

import numpy as np

from textures import TILES


def corners(p):
    """Unique (position, normal, uv) vertices and triangles, creased at the piece's angle."""
    v = p.v
    face_n = []
    for f in p.f:
        q = v[f]
        n = np.zeros(3)
        for i in range(1, len(f) - 1):
            n += np.cross(q[i] - q[0], q[i + 1] - q[0])
        face_n.append(n)
    face_n = np.array(face_n)
    unit = face_n / np.maximum(np.linalg.norm(face_n, axis=1, keepdims=True), 1e-12)
    around = [[] for _ in v]
    for k, f in enumerate(p.f):
        for i in f:
            around[i].append(k)
    limit = np.cos(np.radians(p.sharp))
    index, out, tris = {}, [], []
    tile = TILES.get(p.mat)
    for k, f in enumerate(p.f):
        ids = []
        for c, i in enumerate(f):
            near = [j for j in around[i] if unit[j] @ unit[k] >= limit]
            n = face_n[near].sum(0)
            n = n / max(np.linalg.norm(n), 1e-12)
            uv = p.uv[k][c] / tile if tile else p.uv[k][c]
            uv = np.array([uv[0], 1 - uv[1]])  # glTF measures down from the top
            key = (i, *np.round(n, 2), *np.round(uv, 4))
            if key not in index:
                index[key] = len(out)
                out.append((i, n, uv))
            ids.append(index[key])
        tris += [[ids[0], ids[c], ids[c + 1]] for c in range(1, len(ids) - 1)]
    src = np.array([o[0] for o in out])
    ao = p.ao if p.ao is not None else np.ones(len(v))
    w = p.w[src]
    top = np.argsort(-w, axis=1)[:, :4]
    ww = np.take_along_axis(w, top, 1)
    ww /= ww.sum(1, keepdims=True)
    return {
        "p": v[src].astype("<f4"), "n": np.array([o[1] for o in out]).astype("<f4"),
        "t": np.array([o[2] for o in out]).astype("<f4"),
        "c": np.c_[np.clip(p.color[src], 0, 1), ao[src]],
        "j": np.where(ww > 0, top, 0).astype("<u1"), "w": ww, "i": np.array(tris).astype("<u4"),
    }


