"""The soldiers' materials as tiling textures, drawn from scratch: python3 textures.py OUT

Each material is three images: NAME.webp (colour, neutral where the model tints it), NAME_n.webp
(tangent-space normal, +y up) and NAME_r.webp (glTF packing: occlusion, roughness, metalness).
`TILES` gives the size of one repeat in metres; dress.py lays its uvs out in metres.
"""

import os
import sys
from pathlib import Path

import numpy as np
try:
    from PIL import Image, ImageDraw
except ModuleNotFoundError:  # Blender only reads TILES
    Image = None

TILES = {
    "mail": 0.072,
    "cloth": 0.14,
    "quilt": 0.24,
    "leather": 0.3,
    "steel": 0.4,
    "lamellar": 0.176,
    "wood": 0.5,
    "hair": 0.12,
}
N = 512
rng = np.random.default_rng(1187)
Y, X = np.mgrid[0:N, 0:N] / N


def noise(scale, stretch=(1, 1), octaves=4, n=N):
    """Periodic noise in -1..1 with features about 1/scale of the tile."""
    fy, fx = np.meshgrid(np.fft.fftfreq(n) * n, np.fft.fftfreq(n) * n, indexing="ij")
    f = np.hypot(fx / stretch[0], fy / stretch[1]) / scale
    out = np.zeros((n, n))
    for o in range(octaves):
        band = np.exp(-((f / 2**o - 1) ** 2) * 3)
        out += np.fft.ifft2(np.fft.fft2(rng.standard_normal((n, n))) * band).real / np.sqrt((band**2).mean()) / 1.7**o
    return np.clip(out / out.std() / 2.5, -1, 1)


def blur(a, r):
    fy, fx = np.meshgrid(np.fft.fftfreq(a.shape[0]), np.fft.fftfreq(a.shape[1]), indexing="ij")
    return np.fft.ifft2(np.fft.fft2(a) * np.exp(-2 * (np.pi * r) ** 2 * (fx**2 + fy**2))).real


def step(a, lo, hi):
    t = np.clip((a - lo) / (hi - lo), 0, 1)
    return t * t * (3 - 2 * t)


def cells(count, jitter=0.9, stretch=1.0):
    """Periodic Worley distances: nearest and second nearest, in cell sizes, and the cell's id."""
    k = count
    pts = (np.stack(np.meshgrid(np.arange(k), np.arange(k)), -1) + 0.5 + (rng.random((k, k, 2)) - 0.5) * jitter) / k
    d1, d2, who = np.full((N, N), 9.0), np.full((N, N), 9.0), np.zeros((N, N), int)
    cx, cy = (X * k).astype(int), (Y * k).astype(int)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            ix, iy = (cx + dx) % k, (cy + dy) % k
            p = pts[iy, ix]
            ox = (p[..., 0] - X + 0.5) % 1 - 0.5
            oy = ((p[..., 1] - Y + 0.5) % 1 - 0.5) * stretch
            d = np.hypot(ox, oy) * k
            near = d < d1
            d2 = np.where(near, d1, np.minimum(d2, d))
            who = np.where(near, iy * k + ix, who)
            d1 = np.where(near, d, d1)
    return d1, d2, who


def save(out, name, colour, height, relief, rough, metal, occlusion=None):
    """height in metres; relief exaggerates it."""
    s = TILES[name] / N
    gx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / (2 * s) * relief
    gy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / (2 * s) * relief
    n = np.stack([-gx, gy, np.ones_like(gx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    if occlusion is None:
        occlusion = np.ones((N, N))
    if colour.ndim == 2:
        colour = colour[..., None].repeat(3, -1)

    def put(suffix, a, quality):
        Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)).save(
            out / f"{name}{suffix}.webp", quality=quality, method=6
        )

    put("", colour, 86)
    put("_n", n * 0.5 + 0.5, 90)
    put("_r", np.stack([occlusion, np.broadcast_to(rough, (N, N)), np.broadcast_to(metal, (N, N))], -1), 84)


def mail(out):
    # European four-in-one: rows of rings, each row's rings leaning the other way.
    across, down = 8, 14
    pitch, row = 1 / across, 1 / down
    radius, wire = pitch * 0.62, pitch * 0.125
    top = np.full((N, N), -1.0)
    shade = np.zeros((N, N))
    tones = rng.random((down, across))
    for r in range(-1, down + 1):
        lean = 1 if r % 2 else -1
        for c in range(-1, across + 1):
            x = (X - (c + (r % 2) * 0.5 + 0.25) * pitch + 0.5) % 1 - 0.5
            y = (Y - (r + 0.5) * row + 0.5) % 1 - 0.5
            d = np.hypot(x, y * 1.12)
            off = np.abs(d - radius) / wire
            h = np.sqrt(np.clip(1 - off**2, 0, 1)) * wire + lean * x * 0.42 + y * 0.12
            on = (off < 1) & (h + 0.06 > top)
            top = np.where(on, h + 0.06, top)
            shade = np.where(on, tones[r % down, c % across], shade)
    gap = top < 0
    height = np.where(gap, -wire * 1.4, top) * TILES["mail"]
    grime = step(noise(3), -0.2, 1) * 0.35
    deep = step(blur(np.where(gap, 1.0, 0.0), 5), 0.1, 0.65)
    lit = 0.5 + 0.13 * shade - 0.2 * deep - 0.12 * grime
    lit = np.where(gap, 0.05, lit)
    colour = np.stack([lit * 1.02, lit, lit * 0.97], -1)
    colour[..., 0] += np.where(gap, 0, grime * 0.05)
    save(out, "mail", colour, height, 0.9, np.where(gap, 0.9, 0.4 + 0.2 * grime + 0.1 * shade),
         np.where(gap, 0.0, 1.0), 1 - 0.75 * deep)


def threads(count, warp=1.0):
    """A plain weave of `count` threads: height 0..1."""
    wander = noise(5) * 0.12
    u, v = X * count + wander, Y * count + np.roll(wander, 97, 1)
    tw = rng.random(count) * 0.35 + 0.75
    tv = rng.random(count) * 0.35 + 0.75
    iu, iv = np.floor(u).astype(int) % count, np.floor(v).astype(int) % count
    a = np.sqrt(np.clip(1 - ((u % 1 - 0.5) * 2) ** 2, 0, 1)) * tw[iu]
    b = np.sqrt(np.clip(1 - ((v % 1 - 0.5) * 2) ** 2, 0, 1)) * tv[iv]
    over = (iu + iv) % 2 == 0
    under = 0.45
    return np.where(over, np.maximum(a, b * under), np.maximum(b, a * under) * warp)


def cloth(out):
    w = threads(96)
    slub = noise(4, (1, 5)) * 0.5 + noise(4, (5, 1)) * 0.5
    worn = noise(2)
    lit = 0.7 + 0.2 * w + 0.045 * slub + 0.03 * worn
    save(out, "cloth", lit, blur(w, 0.7) * 0.0005, 0.75, 0.9 - 0.06 * w, 0.0, 0.72 + 0.28 * w)


def quilt(out):
    channels = 7
    u = X * channels
    c = np.abs(u % 1 - 0.5) * 2
    puff = np.sqrt(np.clip(1 - c**2.6, 0, 1))
    # Stitches pull small puckers across every seam.
    pucker = np.sin(Y * 2 * np.pi * 22 + np.floor(u) * 1.7) * np.exp(-((1 - c) / 0.33) ** 2)
    sag = noise(5, (1, 2)) * 0.12
    w = threads(150)
    h = puff * (1 + sag) + 0.09 * pucker + 0.02 * w
    seam = np.exp(-((1 - c) / 0.09) ** 2)
    stitch = seam * (np.sin(Y * 2 * np.pi * 44) > -0.2)
    lit = 0.62 + 0.18 * puff + 0.1 * w + 0.05 * noise(3) - 0.28 * seam + 0.24 * stitch
    save(out, "quilt", lit, blur(h, 1) * 0.0085, 0.85, 0.93, 0.0, 0.5 + 0.5 * puff**0.6)


def leather(out):
    d1, d2, _ = cells(44)
    grain = step(d2 - d1, 0.0, 0.42)
    crease = step(np.abs(noise(4, (1, 1.6))), 0.0, 0.1)
    big = noise(3)
    scuff = step(noise(9, (1, 2.5)), 0.45, 0.95)
    lit = 0.62 + 0.13 * grain * crease + 0.09 * big + 0.16 * scuff
    h = grain * 0.4 + crease * 0.6 + big * 0.7
    save(out, "leather", lit, blur(h, 0.8) * 0.00045, 0.9, 0.62 + 0.16 * scuff - 0.08 * big, 0.0, 0.7 + 0.3 * grain * crease)


def steel(out):
    dents = noise(5, octaves=2)
    grain = noise(60, (1, 9), 2)
    marks = np.zeros((N, N))
    for _ in range(150):
        # Fine scratches, wrapping round the tile.
        a = rng.normal(0.2, 0.7)
        x0, y0, length = rng.random(), rng.random(), rng.uniform(0.03, 0.22)
        t = np.linspace(0, length, int(length * N * 1.5))
        ix = ((x0 + t * np.cos(a)) * N).astype(int) % N
        iy = ((y0 + t * np.sin(a) + 0.01 * np.sin(t * 30)) * N).astype(int) % N
        marks[iy, ix] = np.maximum(marks[iy, ix], rng.uniform(0.3, 1))
    marks = np.clip(blur(marks, 0.6) * 1.6, 0, 1)
    stain = step(noise(4), 0.5, 1.25)
    pits = step(noise(40, octaves=2), 0.55, 0.95) * stain
    lit = 0.63 + 0.03 * dents + 0.035 * grain + 0.09 * marks - 0.14 * stain - 0.14 * pits
    colour = np.stack([lit * (1 + 0.05 * stain), lit, lit * (1 - 0.05 * stain)], -1)
    h = dents * 0.0011 + grain * 0.00002 - marks * 0.00005 - pits * 0.0001
    save(out, "steel", colour, blur(h, 0.8), 1.0, 0.3 + 0.07 * grain - 0.06 * marks + 0.24 * stain + 0.2 * pits, 1.0)


def lamellar(out):
    # Rows of narrow plates, each row overlapping the one below it, laced with cord.
    across, down = 8, 3
    u, v = X * across, Y * down
    odd = np.floor(v) % 2
    u = u + odd * 0.0
    x, y = u % 1 - 0.5, v % 1
    edge = np.abs(x) * 2
    top = 1 - np.sqrt(np.clip(1 - (edge) ** 2, 0, 1)) * 0.11 - 0.02
    plate = (edge < 0.93) & (y > 0.04) & (1 - y < 1 - 0.0)
    crown = np.sqrt(np.clip(1 - (edge * 0.85) ** 2, 0, 1))
    # Lower ends lie proud over the next row; image y runs down the armour.
    lap = 0.35 + 0.65 * y
    rounded = y < 0.93 + 0.05 * np.sqrt(np.clip(1 - edge**2, 0, 1))
    solid = plate & rounded
    h = np.where(solid, crown * 0.35 + lap, 0.0)
    tone = rng.random((down, across))[np.floor(v).astype(int) % down, np.floor(u).astype(int) % across]
    # Two cords a plate, and a horizontal binding under each row's lower edge.
    cord = np.zeros((N, N))
    for cx in (-0.22, 0.22):
        for cy in (0.3, 0.62):
            q = np.hypot((x - cx) / 0.075, (y - cy) / 0.085)
            cord = np.maximum(cord, np.sqrt(np.clip(1 - q**2, 0, 1)))
    band = np.sqrt(np.clip(1 - ((y - 0.17) / 0.06) ** 2, 0, 1)) * (0.8 + 0.2 * np.sin(u * 2 * np.pi * 2.5 + y * 20))
    cord = np.maximum(cord, band)
    worn = step(noise(6), -0.1, 0.9)
    metal = np.where(solid & (cord < 0.15), 1.0, 0.0)
    lit = 0.52 + 0.12 * tone - 0.16 * worn
    colour = np.stack([lit * 1.03, lit, lit * 0.95], -1)
    cloth_ = np.stack([0.4 + 0.12 * cord, 0.07 + 0.03 * cord, 0.05 + 0.02 * cord], -1)
    colour = np.where((cord > 0.15)[..., None], cloth_, colour)
    colour = np.where((~solid & (cord < 0.15))[..., None], 0.07, colour)
    h = h + 0.35 * cord
    save(out, "lamellar", colour, blur(h, 1.1) * 0.0028, 0.95,
         np.where(metal > 0, 0.36 + 0.22 * worn, 0.85), metal,
         np.clip(0.45 + 0.6 * np.where(solid, 1, 0) * step(edge, 1.0, 0.7) + 0.2 * cord, 0, 1))


def wood(out):
    warp = noise(2, (2, 1)) * 0.03
    rings = noise(26, (1, 0.05), 3)
    rings = np.take_along_axis(rings, ((X + warp) * N).astype(int) % N, 1)
    pores = step(noise(70, (1, 0.08), 2), 0.35, 0.9)
    lit = 0.62 + 0.15 * rings - 0.17 * pores + 0.05 * noise(3)
    colour = np.stack([lit * 1.06, lit * 0.93, lit * 0.76], -1)
    save(out, "wood", colour, blur(rings * 0.5 - pores, 0.8) * 0.00035, 1.0, 0.72 + 0.12 * pores, 0.0, 1 - 0.35 * pores)


def hair(out):
    strands = noise(46, (1, 0.05), 3)
    locks = noise(9, (1, 0.12), 2)
    lit = 0.58 + 0.24 * strands + 0.2 * locks
    save(out, "hair", lit, blur(strands * 0.5 + locks, 0.7) * 0.0011, 1.0, 0.62 - 0.08 * strands, 0.0, 0.65 + 0.35 * step(strands + locks, -1, 0.6))


# --- Liveries: what is painted and sewn on a coat and a shield -----------------------------------
# The upper three fifths wrap a coat (front in the middle, 0.30 to 1.55 m high), the lower left is
# the shield's face, the lower right a cloak. Coordinates below are metres.

SIZE = 2048
COAT_X, COAT_Y = SIZE / 1.12, SIZE * 0.6 / 1.25

CREAM, CHALK = (0.86, 0.81, 0.69), (0.9, 0.87, 0.8)
CROSS = (0.55, 0.075, 0.055)
INK = (0.055, 0.052, 0.055)
MADDER = (0.5, 0.13, 0.085)
VERT = (0.06, 0.28, 0.235)
GILT = (0.78, 0.58, 0.24)


class Canvas:
    def __init__(self, coat, shield, cloak=CREAM):
        self.a = np.empty((SIZE, SIZE, 3))
        self.a[:] = coat
        k = int(SIZE * 0.4)
        self.a[SIZE - k:, :k] = shield
        self.a[SIZE - k:, k:] = cloak
        self.shield_mask = np.zeros((SIZE, SIZE), bool)
        self.shield_mask[SIZE - k:, :k] = True

    def fill(self, polygons, colour, to):
        """Polygons in metres painted with soft, slightly uneven edges."""
        big = Image.new("L", (SIZE, SIZE), 0)
        draw = ImageDraw.Draw(big)
        for q in polygons:
            draw.polygon([to(*x) for x in q], fill=255)
        m = np.asarray(big) / 255.0
        k = int(SIZE * 0.4)
        m = blur(m, 1.4)
        part = np.zeros((SIZE, SIZE))
        if to is on_shield:
            part[SIZE - k:, :k] = 1
        elif to is on_cloak:
            part[SIZE - k:, k:] = 1
        else:
            part[:SIZE - k] = 1
        m = m * part
        self.a += (np.asarray(colour) - self.a) * step(m + self.fray, 0.35, 0.65)[..., None]

    fray = 0


def on_coat(x, y):
    return SIZE / 2 + x * COAT_X, SIZE * 0.6 * (1 - (y - 0.30) / 1.25)


def on_back(x, y):
    u, v = on_coat(x, y)
    return u - SIZE / 2, v


def on_back_too(x, y):
    u, v = on_coat(x, y)
    return u + SIZE / 2, v


BACK = (on_back, on_back_too)


def on_shield(x, y):
    k = SIZE * 0.4
    return k / 2 + x * k, SIZE - k / 2 - y * k


def on_cloak(x, y):
    k = SIZE * 0.4
    return SIZE * 0.725 + x * SIZE * 0.55 / 0.9, SIZE - SIZE * (0.02 + 0.36 * (y - 0.35) / 1.15)


def cross(x, y, arm, height, width, flare=1.6, drop=0.0):
    """A cross whose arms widen outward; `drop` lengthens the foot."""
    w, f = width / 2, width / 2 * flare
    up, low = height / 2, height / 2 + drop
    return [
        [(x - w, y - w), (x + w, y - w), (x + f, y - low), (x - f, y - low)],
        [(x - w, y + w), (x + w, y + w), (x + f, y + up), (x - f, y + up)],
        [(x - w, y - w), (x - w, y + w), (x - arm / 2, y + f), (x - arm / 2, y - f)],
        [(x + w, y - w), (x + w, y + w), (x + arm / 2, y + f), (x + arm / 2, y - f)],
        [(x - w, y - w), (x + w, y - w), (x + w, y + w), (x - w, y + w)],
    ]


def star(x, y, r, points=8, inner=0.5, turn=0.0):
    a = np.arange(points * 2) / points * np.pi + turn
    k = np.where(np.arange(points * 2) % 2 == 0, r, r * inner)
    return [[(x + q * np.sin(t), y + q * np.cos(t)) for q, t in zip(k, a)]]


def ringed(x, y, r0, r1, n=96):
    a = np.linspace(0, 2 * np.pi, n)
    out = [(x + r1 * np.sin(t), y + r1 * np.cos(t)) for t in a]
    return [out + [(x + r0 * np.sin(t), y + r0 * np.cos(t)) for t in a[::-1]]]


def band(y0, y1, to, x0=-0.62, x1=0.62):
    return [[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]]


def finish(c, out, name, wear=1.0, dust=(0.5, 0.39, 0.26)):
    """Weave, fading, creases, and the road's dust climbing from the hem."""
    big = lambda a: np.tile(a, (SIZE // N, SIZE // N))
    weave = big(threads(128))
    soft = np.kron(noise(3), np.ones((SIZE // N, SIZE // N)))
    soft = blur(soft, 3)
    blotch = blur(np.kron(noise(7), np.ones((SIZE // N, SIZE // N))), 3)
    shield = c.shield_mask
    a = c.a * (0.86 + 0.14 * weave + 0.05 * soft * wear)[..., None]
    v = (np.arange(SIZE) + 0.5) / SIZE
    h = np.where(v < 0.6, 0.30 + 1.25 * (1 - v / 0.6), 0.35 + 1.15 * (1 - v) / 0.36)[:, None]
    grime = step(0.62 - h + 0.16 * blotch + 0.05 * soft, -0.06, 0.34) * 0.5 * wear
    grime = np.maximum(grime, step(blotch, 0.35, 1.2) * 0.2 * wear)
    lum = a.mean(-1, keepdims=True)
    a += (np.asarray(dust) * (0.55 + 0.6 * lum) - a) * np.where(shield, 0, grime)[..., None]
    # A shield's paint is chipped and knocked down to the wood.
    chips = step(blur(np.kron(noise(26, octaves=3), np.ones((SIZE // N, SIZE // N))), 1.5) + 0.25 * blotch, 0.62, 0.7)
    cuts = np.zeros((SIZE, SIZE))
    k = int(SIZE * 0.4)
    for _ in range(26):
        x, y, t, l = rng.uniform(0.1, 0.9) * k, SIZE - rng.uniform(0.1, 0.9) * k, rng.normal(0.7, 0.8), rng.uniform(20, 170)
        s = np.linspace(0, l, int(l * 2))
        ix, iy = (x + s * np.cos(t)).astype(int), (y + s * np.sin(t)).astype(int)
        ok = (ix > 0) & (ix < k) & (iy > SIZE - k) & (iy < SIZE)
        cuts[iy[ok], ix[ok]] = 1
    chips = np.clip(chips * 0.8 + np.clip(blur(cuts, 1.1) * 2.4, 0, 1), 0, 1) * shield
    a += (np.array([0.42, 0.29, 0.17]) * (0.8 + 0.3 * blotch[..., None]) - a) * chips[..., None] * 0.8
    a = np.where(shield[..., None], a * (0.93 + 0.1 * soft[..., None]), a)
    Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8)).save(out / f"livery-{name}.webp", quality=80, method=6)


def liveries(out):
    def make(name, coat, shield, cloak=CREAM, wear=1.0):
        c = Canvas(coat, shield, cloak)
        c.fray = blur(np.kron(noise(40), np.ones((SIZE // N, SIZE // N))), 2) * 0.12
        return c, lambda: finish(c, out, name, wear)

    c, done = make("knight", CREAM, CHALK)
    for to in (on_coat, *BACK):
        c.fill(cross(0, 1.24, 0.3, 0.33, 0.052, 1.75, 0.03), CROSS, to)
    c.fill(band(0.415, 0.432, on_coat), CROSS, on_coat)
    c.fill(cross(0, 0.03, 1.1, 1.1, 0.15, 1.0), CROSS, on_shield)
    done()

    c, done = make("templar", CHALK, CHALK, CHALK, 0.7)
    c.fill(cross(-0.075, 1.3, 0.12, 0.13, 0.024, 2.4), CROSS, on_coat)
    c.fill(cross(0.0, 1.12, 0.24, 0.26, 0.05, 2.2), CROSS, on_cloak)
    c.fill([[(-0.6, 0.14), (0.6, 0.14), (0.6, 0.6), (-0.6, 0.6)]], INK, on_shield)
    c.fill(cross(0, -0.1, 0.3, 0.32, 0.06, 2.3), CROSS, on_shield)
    done()

    c, done = make("hospitaller", INK, INK, INK, 0.75)
    for to in (on_coat, *BACK):
        c.fill(cross(0, 1.24, 0.25, 0.27, 0.04, 2.6), CHALK, to)
    done()

    c, done = make("sergeant", (0.42, 0.24, 0.13), (0.5, 0.13, 0.085))
    for to in (on_coat, *BACK):
        c.fill(cross(0, 1.25, 0.21, 0.23, 0.04, 1.5), CREAM, to)
    c.fill(band(0.715, 0.735, on_coat), CREAM, on_coat)
    c.fill([[(-0.6, 0.6), (-0.34, 0.6), (0.6, -0.34), (0.6, -0.6)]], CREAM, on_shield)
    c.fill(cross(0.2, 0.24, 0.17, 0.17, 0.045, 1.5), CREAM, on_shield)
    done()

    def on_horse(x, y):
        """A caparison: `x` metres from the middle of each half, `y` above the ground."""
        return SIZE * (0.75 + x), SIZE * (1 - (0.42 + 0.56 * (y - 0.4) / 1.5))

    c, done = make("horse", CHALK, CHALK, CHALK, 0.9)
    c.fill(cross(0, 1.02, 0.27, 0.27, 0.055, 2.3), CROSS, on_horse)
    c.fill([[(-0.3, 0.47), (0.3, 0.47), (0.3, 0.505), (-0.3, 0.505)]], CROSS, on_horse)
    done()

    def roundel(c, field, trim, points):
        c.fill(ringed(0, 0, 0.395, 0.43), trim, on_shield)
        c.fill(ringed(0, 0, 0.225, 0.245), trim, on_shield)
        c.fill(star(0, 0, 0.22, points, 0.55), trim, on_shield)
        c.fill(star(0, 0, 0.17, points, 0.6), field, on_shield)
        for t in np.arange(points * 2) / (points * 2) * 2 * np.pi:
            c.fill(star(0.32 * np.sin(t), 0.32 * np.cos(t), 0.05, 4, 0.45, t), trim, on_shield)

    c, done = make("mamluk", VERT, VERT)
    roundel(c, MADDER, GILT, 8)
    done()
    c, done = make("spearman", VERT, MADDER)
    roundel(c, VERT, CREAM, 6)
    done()


def skins(out):
    """The face, neck and hands are photographs, from MakeHuman's CC0 pack."""
    cache = Path(os.environ.get("CRUSADER_ART_CACHE", Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "crusader-art")) / "skins"
    skin = Image.open(cache / "middleage_lightskinned_male_diffuse.png").convert("RGB")
    skin.resize((1536, 1536), Image.LANCZOS).save(out / "skin.webp", quality=84, method=6)
    # An eye seen from in front: white, veined at the rim, a brown iris with its dark ring.
    y, x = np.mgrid[0:128, 0:128] / 127 - 0.5
    r = np.hypot(x, y) * 2.1
    a = np.arctan2(y, x)
    white = np.array([0.8, 0.76, 0.7]) - np.array([0.1, 0.3, 0.3]) * step(r, 0.45, 1.05)[..., None]
    rays = 0.5 + 0.5 * np.sin(a * 23 + 3 * np.sin(a * 7))
    iris = np.array([0.2, 0.105, 0.045]) * (0.75 + 0.6 * rays * step(r, 0.15, 0.4))[..., None]
    iris = iris * (1 - 0.75 * step(r, 0.4, 0.5))[..., None]
    e = white + (iris - white) * (1 - step(r, 0.48, 0.54))[..., None]
    e = e * step(r, 0.18, 0.23)[..., None]
    Image.fromarray((np.clip(e, 0, 1) * 255).astype(np.uint8)).save(out / "eye.webp", quality=92, method=6)


def main(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    if "--liveries" not in sys.argv:
        for make in (mail, cloth, quilt, leather, steel, lamellar, wood, hair):
            make(out)
    skins(out)
    liveries(out)


if __name__ == "__main__":
    main(sys.argv[1])
