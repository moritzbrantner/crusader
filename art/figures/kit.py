"""Mesh tools for the figure build: pieces of clothing and armour as numpy meshes with skin
weights, tints and material names, the Blender operations they need, and a Cycles preview."""

import math

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

TAU = math.tau


def srgb(h):
    c = np.array([(h >> 16) & 255, (h >> 8) & 255, h & 255]) / 255
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def ease(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


class Piece:
    """v (n,3); f list of vertex loops; uv list of (loop,2) arrays; w (n,joints); color (n,3)
    linear tint; mat a material name; sharp the crease angle in degrees."""

    def __init__(self, v, f, w=None, uv=None, color=(1, 1, 1), mat="cloth", sharp=60, name=""):
        self.v = np.asarray(v, float).reshape(-1, 3)
        self.f = [list(map(int, x)) for x in f]
        self.w = w
        self.uv = uv if uv is not None else [np.zeros((len(x), 2)) for x in self.f]
        c = np.asarray(color, float)
        self.color = np.tile(c, (len(self.v), 1)) if c.ndim == 1 else c
        self.mat, self.sharp, self.name = mat, sharp, name
        self.ao = None
        self.detail = 1.0  # decimation weight for distant models

    def copy(self, **kw):
        p = Piece(self.v.copy(), self.f, None if self.w is None else self.w.copy(),
                  [u.copy() for u in self.uv], self.color.copy(), self.mat, self.sharp, self.name)
        p.ao = None if self.ao is None else self.ao.copy()
        p.detail = self.detail
        for k, x in kw.items():
            setattr(p, k, x)
        return p

    def normals(self):
        n = np.zeros_like(self.v)
        for f in self.f:
            p = self.v[f]
            c = np.zeros(3)
            for i in range(1, len(f) - 1):
                c += np.cross(p[i] - p[0], p[i + 1] - p[0])
            n[f] += c
        return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)

    def keep(self, faces):
        """Only these faces, dropping loose vertices."""
        f = [self.f[i] for i in faces]
        used = sorted({i for x in f for i in x})
        remap = {o: n for n, o in enumerate(used)}
        p = Piece(self.v[used], [[remap[i] for i in x] for x in f],
                  None if self.w is None else self.w[used], [self.uv[i] for i in faces],
                  self.color[used], self.mat, self.sharp, self.name)
        p.detail = self.detail
        return p

    def where(self, test):
        """Faces whose centre passes test(centre)."""
        return self.keep([i for i, f in enumerate(self.f) if test(self.v[f].mean(0))])

    def edges(self):
        return {tuple(sorted((a, b))) for f in self.f for a, b in zip(f, f[1:] + f[:1])}

    def smooth(self, times, factor=0.5, fixed=None):
        e = np.array(sorted(self.edges()))
        count = np.bincount(e.ravel(), minlength=len(self.v)).astype(float)[:, None]
        hold = np.zeros(len(self.v), bool) if fixed is None else fixed
        for _ in range(times):
            s = np.zeros_like(self.v)
            np.add.at(s, e[:, 0], self.v[e[:, 1]])
            np.add.at(s, e[:, 1], self.v[e[:, 0]])
            t = self.v + factor * (s / np.maximum(count, 1) - self.v)
            self.v = np.where(hold[:, None], self.v, t)
        return self

    def border(self):
        seen = {}
        for f in self.f:
            for a, b in zip(f, f[1:] + f[:1]):
                k = tuple(sorted((a, b)))
                seen[k] = seen.get(k, 0) + 1
        m = np.zeros(len(self.v), bool)
        for (a, b), n in seen.items():
            if n == 1:
                m[a] = m[b] = True
        return m

    def inflate(self, d):
        self.v = self.v + self.normals() * (np.asarray(d)[:, None] if np.ndim(d) else d)
        return self

    def flip(self):
        self.f = [x[::-1] for x in self.f]
        self.uv = [u[::-1] for u in self.uv]
        return self

    def moved(self, matrix=None, offset=None):
        if matrix is not None:
            m = np.asarray(matrix, float)
            self.v = self.v @ m[:3, :3].T
            if np.linalg.det(m[:3, :3]) < 0:
                self.flip()
        if offset is not None:
            self.v = self.v + np.asarray(offset, float)
        return self

    def rigid(self, body, joint):
        self.w = np.zeros((len(self.v), len(body.names)))
        self.w[:, body.index[joint]] = 1
        return self

    def project_uv(self, fn):
        """Per-corner uv from fn(points) -> (n,2); the seam of an angular u is unwrapped per face
        when fn returns u in turns via `fn.turn` (the uv length of one turn)."""
        turn = getattr(fn, "turn", None)
        self.uv = []
        for f in self.f:
            u = fn(self.v[f])
            if turn:
                u = u.copy()
                u[:, 0] -= np.round((u[:, 0] - u[0, 0]) / turn) * turn
            self.uv.append(u)
        return self


def merge(*pieces):
    """One piece out of several with the same material."""
    v, f, uv, w, c, n = [], [], [], [], [], 0
    for p in pieces:
        v.append(p.v)
        f += [[i + n for i in x] for x in p.f]
        uv += p.uv
        w.append(p.w)
        c.append(p.color)
        n += len(p.v)
    out = Piece(np.concatenate(v), f, None if w[0] is None else np.concatenate(w), uv,
                np.concatenate(c), pieces[0].mat, pieces[0].sharp, pieces[0].name)
    out.detail = max(p.detail for p in pieces)
    return out


# --- Blender round trips -------------------------------------------------------------------


def to_mesh(p, name="piece"):
    m = bpy.data.meshes.new(name)
    m.from_pydata([tuple(x) for x in p.v], [], p.f)
    layer = m.uv_layers.new(name="uv")
    flat = np.concatenate(p.uv) if p.uv else np.zeros((0, 2))
    layer.data.foreach_set("uv", flat.astype(np.float32).ravel())
    col = m.attributes.new("tint", "FLOAT_COLOR", "POINT")
    col.data.foreach_set("color", np.c_[p.color, np.ones(len(p.v))].astype(np.float32).ravel())
    m.update()
    return m


def to_object(p, name="piece"):
    o = bpy.data.objects.new(name, to_mesh(p, name))
    bpy.context.scene.collection.objects.link(o)
    if p.w is not None:
        for j in np.nonzero(p.w.max(0) > 0)[0]:
            g = o.vertex_groups.new(name=str(j))
            for i in np.nonzero(p.w[:, j] > 0)[0]:
                g.add([int(i)], float(p.w[i, j]), "REPLACE")
    return o


def from_object(o, like):
    """The object with its modifiers applied, as a piece."""
    dg = bpy.context.evaluated_depsgraph_get()
    m = o.evaluated_get(dg).to_mesh()
    v = np.empty(len(m.vertices) * 3)
    m.vertices.foreach_get("co", v)
    f = [list(x.vertices) for x in m.polygons]
    layer = m.uv_layers[0].data
    uv = [np.array([layer[i].uv[:] for i in x.loop_indices]) for x in m.polygons]
    w = None
    if like.w is not None:
        w = np.zeros((len(m.vertices), like.w.shape[1]))
        names = [int(g.name) for g in o.vertex_groups]
        for i, x in enumerate(m.vertices):
            for g in x.groups:
                w[i, names[g.group]] = g.weight
        w /= np.maximum(w.sum(1, keepdims=True), 1e-9)
    col = np.empty(len(m.vertices) * 4)
    m.attributes["tint"].data.foreach_get("color", col)
    out = Piece(v.reshape(-1, 3), f, w, uv, col.reshape(-1, 4)[:, :3], like.mat, like.sharp, like.name)
    out.detail = like.detail
    return out


def modified(p, *mods):
    """The piece through Blender modifiers: (type, {settings})."""
    o = to_object(p)
    for kind, settings in mods:
        m = o.modifiers.new(kind, kind)
        for k, x in settings.items():
            setattr(m, k, x)
    out = from_object(o, p)
    bpy.data.objects.remove(o, do_unlink=True)
    return out


def subdivide(p, levels=1):
    return modified(p, ("SUBSURF", {"levels": levels, "render_levels": levels}))


def thicken(p, depth, rim=True):
    """An inner side, so an open edge shows cloth or plate of real thickness."""
    return modified(p, ("SOLIDIFY", {"thickness": depth, "offset": -1, "use_rim": rim}))


def decimate(p, ratio):
    if ratio >= 1:
        return p
    q = modified(p, ("TRIANGULATE", {}), ("DECIMATE", {"ratio": ratio, "use_collapse_triangulate": True}))
    return q


def bevel(p, width, segments=2, angle=30):
    return modified(p, ("BEVEL", {"width": width, "segments": segments, "limit_method": "ANGLE",
                                  "angle_limit": math.radians(angle), "harden_normals": False}))


# --- Shapes --------------------------------------------------------------------------------


def grid(rows, closed=True, uv=None, **kw):
    """Quads between equally long rows of points; the rows run round (closed) or across."""
    rows = [np.asarray(r, float) for r in rows]
    n, k = len(rows), len(rows[0])
    v = np.concatenate(rows)
    f, uvs = [], []
    span = k if closed else k - 1
    for i in range(n - 1):
        for j in range(span):
            a, b = i * k + j, i * k + (j + 1) % k
            f.append([a, b, b + k, a + k])
            u0, u1 = j / span, (j + 1) / span
            t0, t1 = i / (n - 1), (i + 1) / (n - 1)
            uvs.append(np.array([[u0, t0], [u1, t0], [u1, t1], [u0, t1]]))
    if uv is not None:
        uvs = [u * np.asarray(uv) for u in uvs]
    return Piece(v, f, None, uvs, **kw)


def ring(radius_x, radius_z, y, n, centre=(0, 0), phase=0.0, power=2.0):
    """Points of a horizontal (super)ellipse, clockwise from the front seen from above."""
    a = np.arange(n) / n * TAU + phase
    s, c = np.sin(a), -np.cos(a)
    e = 2 / power
    x = np.sign(s) * np.abs(s) ** e * radius_x + centre[0]
    z = np.sign(c) * np.abs(c) ** e * radius_z + centre[1]
    return np.c_[x, np.full(n, y), z]


def lathe(profile, n=32, centre=(0, 0), squash=1.0, **kw):
    """Revolves (radius, y) about y; the uv runs in metres."""
    rows = [ring(r, r * squash, y, n, centre) for r, y in profile]
    p = grid(rows, **kw)
    length = np.r_[0, np.cumsum(np.linalg.norm(np.diff(np.array(profile), axis=0), axis=1))]
    big = max(r for r, _ in profile) * TAU
    out = []
    for i in range(len(profile) - 1):
        for j in range(n):
            out.append(np.array([[j / n * big, length[i]], [(j + 1) / n * big, length[i]],
                                 [(j + 1) / n * big, length[i + 1]], [j / n * big, length[i + 1]]]))
    p.uv = out
    return p.flip() if np.dot(p.normals()[len(p.v) // 2], p.v[len(p.v) // 2] - p.v.mean(0)) < 0 else p


def tube(path, radii, n=8, uv=(1, 1), flat=1.0, up=(0, 1, 0), caps=True, **kw):
    """A tube along a path; flat < 1 squashes it along the side facing `up`."""
    path = np.asarray(path, float)
    radii = np.broadcast_to(radii, (len(path),))
    rows = []
    t = np.gradient(path, axis=0)
    t /= np.linalg.norm(t, axis=1, keepdims=True)
    side = np.cross(t[0], up)
    if np.linalg.norm(side) < 1e-3:
        side = np.cross(t[0], (1, 0, 0))
    side /= np.linalg.norm(side)
    for c, d, r in zip(path, t, radii):
        side = side - d * side.dot(d)
        side /= np.linalg.norm(side)
        other = np.cross(d, side)
        a = np.arange(n) / n * TAU
        rows.append(c + r * (np.outer(np.cos(a), side) + np.outer(np.sin(a) * flat, other)))
    p = grid(rows, uv=uv, **kw)
    if caps:
        k = len(p.v)
        p.v = np.r_[p.v, [path[0], path[-1]]]
        p.color = np.r_[p.color, p.color[:2]]
        last = (len(path) - 1) * n
        for j in range(n):
            p.f += [[k, (j + 1) % n, j], [k + 1, last + j, last + (j + 1) % n]]
            p.uv += [np.zeros((3, 2)), np.zeros((3, 2))]
    return orient(p)


def box(half, centre=(0, 0, 0), **kw):
    h = np.asarray(half, float)
    v = np.array([[x, y, z] for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]) * h + centre
    f = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]]
    p = Piece(v, f, sharp=kw.pop("sharp", 30), **kw)
    n = p.normals()
    p.uv = []
    for x in f:
        q = p.v[x]
        d = np.abs(np.cross(q[1] - q[0], q[2] - q[0]))
        axis = int(d.argmax())
        p.uv.append(np.delete(q, axis, axis=1))
    return orient(p)


def ball(radius, at, n=12, squash=(1, 1, 1), **kw):
    rows = []
    for i in range(n // 2 + 1):
        a = math.pi * i / (n // 2)
        r = max(math.sin(a), 1e-3)
        rows.append(ring(r, r, math.cos(a), n) * radius * np.asarray(squash) + at)
    return orient(grid(rows, uv=(radius * 6, radius * 3), **kw))


def orient(p):
    """Turns a closed convex-ish shape's faces outward (by signed volume)."""
    vol = 0
    c = p.v.mean(0)
    for f in p.f:
        q = p.v[f] - c
        for i in range(1, len(f) - 1):
            vol += np.dot(q[0], np.cross(q[i], q[i + 1]))
    return p.flip() if vol < 0 else p


def metres_uv(p, scale=1.0, axis=(0, 1, 0), centre=(0, 0, 0)):
    """Cylindrical uv in metres about an axis: tiling materials keep one texel size."""
    a = np.asarray(axis, float) / np.linalg.norm(axis)
    side = np.cross(a, (0, 0, 1.0))
    side = side / np.linalg.norm(side) if np.linalg.norm(side) > 1e-3 else np.array([1.0, 0, 0])
    other = np.cross(a, side)
    q = p.v - centre
    r = np.linalg.norm(q - np.outer(q @ a, a), axis=1)
    turn = max(round(float(np.median(r)) * TAU * scale * 8) / 8, 0.125)

    def fn(x):
        x = x - centre
        return np.c_[np.arctan2(x @ side, -(x @ other)) / TAU * turn, (x @ a) * scale]

    fn.turn = turn
    return p.project_uv(fn)


# --- Skinning and surfaces -----------------------------------------------------------------


class Surface:
    """A mesh to cast rays at and take skin weights from."""

    def __init__(self, v, f, w):
        self.v, self.w = v, w
        self.f = f
        self.bvh = BVHTree.FromPolygons([Vector(x) for x in v], f)
        used = sorted({i for x in f for i in x})
        self.kd = KDTree(len(used))
        for i in used:
            self.kd.insert(Vector(v[i]), i)
        self.kd.balance()

    def weights(self, points, k=6, power=2):
        out = np.zeros((len(points), self.w.shape[1]))
        for i, p in enumerate(points):
            near = self.kd.find_n(Vector(p), k)
            s = np.array([1 / max(d, 1e-4) ** power for _, _, d in near])
            out[i] = (s / s.sum()) @ self.w[[j for _, j, _ in near]]
        return out

    def ray(self, origin, direction, far=2.0):
        """The farthest hit along a ray, from outside in: the outline a wrap must clear."""
        d = np.asarray(direction, float)
        d = d / np.linalg.norm(d)
        start = np.asarray(origin, float) + d * far
        hit = self.bvh.ray_cast(Vector(start), Vector(-d), far)
        return far - hit[3] if hit[0] is not None else None

    def clear(self, p, gap):
        """Pushes a piece's vertices at least gap outside this surface."""
        for i, x in enumerate(p.v):
            at, n, _, _ = self.bvh.find_nearest(Vector(x))
            if at is None:
                continue
            d = (Vector(x) - at).dot(n)
            if d < gap:
                p.v[i] = np.array(Vector(x) + n * (gap - d))
        return p


def occlusion(pieces, rays=40, reach=0.45, floor=0.25):
    """Bakes ambient occlusion among the pieces into each one's `ao`."""
    v, f, n = [], [], 0
    for p in pieces:
        v += [Vector(x) for x in p.v]
        f += [[i + n for i in x] for x in p.f]
        n += len(p.v)
    tree = BVHTree.FromPolygons(v, f)
    k = np.arange(rays) + 0.5
    phi = np.pi * (1 + 5**0.5) * k
    z = np.sqrt(1 - k / rays)  # cosine-weighted
    dirs = np.c_[np.cos(phi) * np.sqrt(1 - z * z), np.sin(phi) * np.sqrt(1 - z * z), z]
    for p in pieces:
        normals = p.normals()
        p.ao = np.ones(len(p.v))
        for i, (x, nn) in enumerate(zip(p.v, normals)):
            t = np.cross(nn, (0, 1, 0) if abs(nn[1]) < 0.9 else (1, 0, 0))
            t /= np.linalg.norm(t) + 1e-12
            b = np.cross(nn, t)
            world = dirs @ np.array([t, b, nn])
            open_ = 0.0
            o = Vector(x + nn * 0.004)
            for d in world:
                h = tree.ray_cast(o, Vector(d), reach)
                open_ += 1 if h[0] is None else (h[3] / reach) ** 0.7
            p.ao[i] = floor + (1 - floor) * open_ / rays
    return pieces


# --- Preview -------------------------------------------------------------------------------


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def preview(pieces, path, materials, views=((25, 8),), size=(900, 1100), look=(0, 0.92, 0), dist=3.4,
            lens=60, samples=40, ground=True):
    """Renders the pieces with their game textures in Cycles, one image per (azimuth, elevation)."""
    scene = bpy.context.scene
    for o in list(scene.collection.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    root = bpy.data.objects.new("root", None)
    scene.collection.objects.link(root)
    root.rotation_euler = (math.radians(90), 0, 0)
    for p in pieces:
        q = p.copy()
        if q.ao is not None:
            q.color = q.color * q.ao[:, None]
        o = to_object(Piece(q.v, q.f, None, q.uv, q.color, q.mat))
        o.parent = root
        m = o.data
        m.shade_auto_smooth() if hasattr(m, "shade_auto_smooth") else None
        for poly in m.polygons:
            poly.use_smooth = True
        try:
            m.set_sharp_from_angle(angle=math.radians(p.sharp))
        except AttributeError:
            pass
        m.materials.append(materials(p.mat))
    if ground:
        bpy.ops.mesh.primitive_plane_add(size=30)
        gm = bpy.data.materials.new("ground")
        gm.use_nodes = True
        bs = next(n for n in gm.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        bs.inputs["Base Color"].default_value = (0.42, 0.31, 0.2, 1)
        bs.inputs["Roughness"].default_value = 0.95
        bpy.context.object.data.materials.append(gm)
    world = bpy.data.worlds.new("w")
    scene.world = world
    world.use_nodes = True
    bg = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs[0].default_value = (0.45, 0.6, 0.85, 1)
    bg.inputs[1].default_value = 0.75
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy, sun.angle = 4.2, 0.02
    sun.color = (1, 0.9, 0.75)
    so = bpy.data.objects.new("sun", sun)
    so.rotation_euler = (math.radians(50), 0, math.radians(35))
    scene.collection.objects.link(so)
    cam = bpy.data.cameras.new("cam")
    cam.lens = lens
    co = bpy.data.objects.new("cam", cam)
    scene.collection.objects.link(co)
    scene.camera = co
    scene.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    try:
        prefs.compute_device_type = "OPTIX"
        prefs.get_devices()
        for d in prefs.devices:
            d.use = d.type != "CPU"
        scene.cycles.device = "GPU"
    except TypeError:
        pass
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.view_settings.view_transform = "AgX"
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.image_settings.file_format = "PNG"
    at = Vector((look[0], -look[2], look[1]))
    files = []
    for i, (az, el) in enumerate(views):
        a, e = math.radians(az), math.radians(el)
        # Azimuth 0 looks at the front (-z in the game is +y here).
        d = Vector((math.sin(a) * math.cos(e), math.cos(a) * math.cos(e), math.sin(e)))
        co.location = at + d * dist
        co.rotation_euler = (at - co.location).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = path if len(views) == 1 else path.replace(".png", f"-{i}.png")
        bpy.ops.render.render(write_still=True)
        files.append(scene.render.filepath)
    return files
