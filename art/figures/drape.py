"""Garments with the folds of real cloth. A piece is cut roomy; NeDO (nedo.py) lets it fall once on the
standing body with its seams drawn in, and the fallen shape is what the soldier wears.

The results are kept in drapes/, so a build needs no graphics card unless a cut changes:
`build.py -- --stage DIR` writes what has to fall again, drape.sh does all of it.
"""

import hashlib
import os

import bmesh
import numpy as np

HERE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "drapes")
STAGE = None  # the directory cut pieces are left in to fall, or None to require their results
LOOSE = False  # for a quick look: what has not fallen yet stays as it was cut
FRAMES, DRAWN = 75, 25  # of the fall, and those over which the seams close


def loops(p):
    """The piece's open edges, each as its vertices in order round it."""
    count, way = {}, {}
    for f in p.f:
        for a, b in zip(f, f[1:] + f[:1]):
            k = (min(a, b), max(a, b))
            count[k] = count.get(k, 0) + 1
    for (a, b), n in count.items():
        if n == 1:
            way.setdefault(a, []).append(b)
            way.setdefault(b, []).append(a)
    out, seen = [], set()
    for start in way:
        if start in seen:
            continue
        ring, at = [], start
        while at is not None:
            seen.add(at)
            ring.append(at)
            at = next((x for x in way[at] if x not in seen), None)
        out.append(ring)
    return out


def even(p, times=16):
    """Runs cut edges smooth: they follow the suit's faces in steps."""
    for ring in loops(p):
        for _ in range(times):
            x = p.v[ring]
            p.v[ring] = x * 0.5 + (np.roll(x, 1, 0) + np.roll(x, -1, 0)) * 0.25
    return p


def solid(piece, over):
    """The body as one closed mesh, `over` thicker for what is worn beneath."""
    q = piece.copy()
    q.inflate(over)
    m = bmesh.new()
    vs = [m.verts.new(x) for x in q.v]
    for f in q.f:
        m.faces.new([vs[i] for i in f])
    bmesh.ops.holes_fill(m, edges=[e for e in m.edges if e.is_boundary], sides=0)
    bmesh.ops.triangulate(m, faces=m.faces[:])
    bmesh.ops.recalc_face_normals(m, faces=m.faces[:])
    m.verts.index_update()
    v = np.array([x.co[:] for x in m.verts])
    f = np.array([[x.index for x in t.verts] for t in m.faces])
    assert not any(e.is_boundary for e in m.edges), "the body is not closed"
    m.free()
    return v, f


def fall(name, p, body, pins, goal, cloth="wool"):
    """The piece as it lies once it has fallen. `pins` are held vertices, drawn to `goal`."""
    held = np.zeros(len(p.v), bool)
    held[pins] = True
    end = p.v.copy()
    end[pins] = goal
    tri = np.array([[f[0], f[i], f[i + 1]] for f in p.f for i in range(1, len(f) - 1)])
    h = hashlib.sha256()
    for a in (np.round(p.v, 3), tri, held, np.round(end, 3), np.round(body[0], 3)):
        h.update((np.asarray(a) + 0.0).tobytes())
    h.update(f"{cloth} {FRAMES} {DRAWN}".encode())
    key = h.hexdigest()[:16]
    path = os.path.join(HERE, name + ".npz")
    if os.path.exists(path):
        kept = np.load(path)
        if str(kept["key"]) == key:
            p.v = kept["fallen"].astype(float) / 1e4
            return p
    if LOOSE:
        return p
    if STAGE is None:
        raise SystemExit(f"{name} was cut anew and has to fall: run art/figures/drape.sh")
    np.savez(
        os.path.join(STAGE, name + ".npz"), key=key, rest=p.v, triangles=tri, pins=held, goal=end,
        body=body[0], body_triangles=body[1], frames=FRAMES, drawn=DRAWN, cloth=cloth,
    )
    print(f"cut {name}: {len(p.v)} points, {held.sum()} held")
    return p
