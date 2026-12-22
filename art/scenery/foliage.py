"""Draws the leaf atlas: 4 × 4 cells of 512 px, albedo and alpha, each a sprig, frond or tuft
drawn leaf by leaf (back to front, dark to light). The kit's cards map to these cells.

usage: python3 foliage.py
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).parents[2] / "crates/crusader-client/assets/scenery"
CELL = 512
K = 3  # supersampling


class Cell:
    def __init__(self, seed, w=1, h=1):
        self.rng = np.random.default_rng(seed)
        self.w, self.h = w * CELL * K, h * CELL * K
        self.im = Image.new("RGBA", (self.w, self.h), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.im)

    def p(self, x, y):
        """Unit coordinates (x across, y up) to pixels."""
        return x * self.w, (1 - y) * self.h

    def col(self, c, k=1.0):
        return tuple(int(np.clip(v * k * 255, 0, 255)) for v in c) + (255,)

    def stroke(self, pts, r0, r1, c):
        n = len(pts)
        for i in range(n - 1):
            r = (r0 + (r1 - r0) * i / (n - 1)) * CELL * K
            a, b = self.p(*pts[i]), self.p(*pts[i + 1])
            self.d.line([a, b], fill=self.col(c), width=max(1, int(2 * r)))
            self.d.ellipse([b[0] - r, b[1] - r, b[0] + r, b[1] + r], fill=self.col(c))

    def leaf(self, x, y, t, length, width, c, bend=0.0, blunt=0.0, lobes=0):
        """A lens from its stalk at (x, y) toward angle t; the halves catch light unequally."""
        n = 12
        left, right, mid = [], [], []
        for i in range(n + 1):
            s = i / n
            a = t + bend * s
            cx = x + np.cos(a) * length * s
            cy = y + np.sin(a) * length * s * self.w / self.h
            prof = np.sin(np.pi * s ** (1 - 0.35 * blunt)) ** (1 - 0.4 * blunt)
            if lobes:
                prof *= 0.78 + 0.22 * np.cos(s * np.pi * 2 * lobes)
            r = width * prof
            nx, ny = -np.sin(a) * r, np.cos(a) * r * self.w / self.h
            left.append(self.p(cx + nx, cy + ny))
            right.append(self.p(cx - nx, cy - ny))
            mid.append(self.p(cx, cy))
        self.d.polygon(left + mid[::-1], fill=self.col(c, 1.1))
        self.d.polygon(right + mid[::-1], fill=self.col(c, 0.84))
        if width * CELL > 4:
            self.d.line(mid, fill=self.col(c, 1.3), width=K)

    def blade(self, x, y, t, length, width, c0, c1, bend):
        """A grass blade, darker at its foot."""
        n = 10
        px, py = x, y
        for i in range(n):
            s = i / n
            a = t + bend * s * s
            qx = px + np.cos(a) * length / n
            qy = py + np.sin(a) * length / n
            w = width * (1 - s * 0.85)
            c = [c0[k] + (c1[k] - c0[k]) * s for k in range(3)]
            self.d.line([self.p(px, py), self.p(qx, qy)], fill=self.col(c), width=max(2, int(w * self.w * 2)))
            px, py = qx, qy
        return px, py

    def done(self):
        im = self.im.resize((self.w // K, self.h // K), Image.LANCZOS)
        a = np.asarray(im, np.float32) / 255
        # Colour runs out past the edges, so mip levels do not darken.
        rgb, alpha = a[..., :3], a[..., 3:]
        know = rgb * alpha
        weight = alpha.copy()
        out = np.where(alpha > 0.02, rgb, 0)
        filled = alpha > 0.02
        step = 2
        while step < 600:
            for ax in (0, 1):
                know = know + np.roll(know, step, ax) + np.roll(know, -step, ax)
                weight = weight + np.roll(weight, step, ax) + np.roll(weight, -step, ax)
            new = (weight > 1e-4) & ~filled
            out = np.where(new, know / np.maximum(weight, 1e-4), out)
            filled |= new
            know, weight = know / 9, weight / 9
            step *= 2
        return np.concatenate([out, alpha], 2)


def vary(rng, c, k=0.12, hue=0.05):
    g = rng.uniform(1 - k, 1 + k)
    return [np.clip(v * g * rng.uniform(1 - hue, 1 + hue), 0, 1) for v in c]


def curve(x, y, t, length, bend, n=14):
    pts = [(x, y)]
    for i in range(n):
        a = t + bend * i / n
        x, y = x + np.cos(a) * length / n, y + np.sin(a) * length / n
        pts.append((x, y))
    return pts


def sprig(seed, leaf_len, leaf_w, tones, twigs, per, spread=0.9, blunt=0.0, lobes=0, bark=(0.33, 0.27, 0.2), droop=0.4):
    """A bough filling its cell from the foot upward: layered twigs with leaves in pairs."""
    c = Cell(seed)
    r = c.rng
    for layer in range(3):
        lit = 0.55 + 0.23 * layer
        for _ in range(twigs):
            t = np.pi / 2 + r.normal(0, spread)
            x0, y0 = 0.5 + r.normal(0, 0.1), r.uniform(0.02, 0.4)
            length = r.uniform(0.3, 0.55)
            pts = curve(x0, y0, t, length, r.normal(0, droop))
            c.stroke(pts, 0.004, 0.0015, [v * lit for v in bark])
            for k in range(per):
                s = (k + 0.6) / per
                i = min(len(pts) - 2, int(s * (len(pts) - 1)))
                (x, y), (xn, yn) = pts[i], pts[i + 1]
                along = np.arctan2(yn - y, xn - x)
                for side in (-1, 1):
                    if r.random() < 0.12:
                        continue
                    a = along + side * r.uniform(0.5, 1.15)
                    tone = tones[r.integers(len(tones))]
                    L = leaf_len * r.uniform(0.7, 1.15)
                    ex, ey = x + np.cos(a) * L, y + np.sin(a) * L
                    if not (0.01 < ex < 0.99 and 0.0 < ey < 0.99 and 0.01 < x < 0.99 and y < 0.99):
                        continue
                    c.leaf(x, y, a, L, leaf_w * r.uniform(0.8, 1.15), vary(r, [v * lit * 1.05 for v in tone]), r.normal(0, 0.35), blunt, lobes)
    return c.done()


OLIVE = [(0.43, 0.46, 0.31), (0.36, 0.40, 0.25), (0.52, 0.54, 0.41), (0.60, 0.61, 0.50)]
OAK = [(0.33, 0.37, 0.18), (0.28, 0.33, 0.15), (0.40, 0.42, 0.21), (0.46, 0.43, 0.24)]
SCRUB = [(0.47, 0.45, 0.28), (0.40, 0.39, 0.24), (0.55, 0.49, 0.33), (0.50, 0.42, 0.29)]


def cypress():
    c = Cell(31)
    r = c.rng
    for layer in range(4):
        lit = 0.5 + 0.2 * layer
        for _ in range(26):
            x, y = 0.5 + r.normal(0, 0.15), r.uniform(0.0, 0.62)
            for x1, y1 in (pts := curve(x, y, np.pi / 2 + (x - 0.5) * 1.8 + r.normal(0, 0.25), r.uniform(0.2, 0.34), (0.5 - x) * 1.2, 16)):
                for side in (-1, 1):
                    a = np.pi / 2 + side * r.uniform(0.25, 0.8)
                    if 0.02 < x1 < 0.98 and y1 < 0.93:
                        c.leaf(x1, y1, a, r.uniform(0.03, 0.055), 0.0062, vary(r, [v * lit for v in (0.27, 0.31, 0.20)], 0.2))
            c.stroke(pts, 0.003, 0.001, (0.2 * lit, 0.22 * lit, 0.13 * lit))
    return c.done()


def acacia():
    c = Cell(41)
    r = c.rng
    for layer in range(3):
        lit = 0.6 + 0.2 * layer
        for _ in range(24):
            x, y = r.uniform(0.18, 0.82), r.uniform(0.1, 0.7)
            pts = curve(x, y, r.uniform(0.2, np.pi - 0.2), r.uniform(0.14, 0.26), r.normal(0, 0.7), 18)
            c.stroke(pts, 0.0025, 0.001, (0.36 * lit, 0.3 * lit, 0.2 * lit))
            for i in range(2, len(pts) - 1):
                (x0, y0), (x1, y1) = pts[i], pts[i + 1]
                t = np.arctan2(y1 - y0, x1 - x0)
                for side in (-1, 1):
                    if 0.02 < x0 < 0.98 and 0.02 < y0 < 0.95:
                        c.leaf(x0, y0, t + side * 1.2, r.uniform(0.026, 0.045), 0.0055, vary(r, [v * lit for v in (0.45, 0.48, 0.26)], 0.15))
    return c.done()


def frond(seed, dead=False):
    """A date palm's frond lying along x: a stiff rib with leaflets swept toward its tip."""
    c = Cell(seed, 2, 1)
    r = c.rng
    tone = (0.52, 0.43, 0.27) if dead else (0.41, 0.42, 0.27)
    rib = lambda s: (0.01 + 0.96 * s, 0.5 + 0.02 * np.sin(s * 3))
    for layer in range(2):
        for i in range(120):
            s = 0.1 + 0.9 * i / 120
            x, y = rib(s)
            for side in (-1, 1):
                if dead and r.random() < 0.3:
                    continue
                reach = np.sin(np.pi * min(1, s * 0.86 + 0.12)) ** 0.6
                a = side * (1.02 - 0.62 * s + r.normal(0, 0.07 if not dead else 0.25))
                L = 0.17 * reach * r.uniform(0.85, 1.1)
                L = min(L, (0.985 - x) / max(0.05, np.cos(a)))
                k = (0.72 + 0.3 * layer) * (1.06 if side > 0 else 0.92)
                c.leaf(x, y, a, L, 0.0036, vary(r, [v * k for v in tone], 0.14), -side * 0.18)
    c.stroke([rib(s) for s in np.linspace(0, 0.98, 40)], 0.011, 0.002, (0.55, 0.49, 0.32))
    return c.done()


def tuft(seed, count, tall, tones, foot, width=0.0042, heads=0.0, lean=0.26, curl=0.5, spread=0.13):
    c = Cell(seed)
    r = c.rng
    for i in range(count):
        front = i / count
        x = 0.5 + r.normal(0, spread)
        t = np.pi / 2 - (x - 0.5) * 1.6 + r.normal(0, lean)
        L = tall * r.uniform(0.5, 1.0)
        L = min(L, 0.97)
        tone = vary(r, tones[r.integers(len(tones))], 0.14)
        k = 0.62 + 0.42 * front
        bend = r.normal(0, curl) + (0.5 - x) * -0.8
        # Keep blades within the cell.
        ex = x + np.cos(t + bend * 0.5) * L
        if ex < 0.03 or ex > 0.97:
            bend, t = -bend * 0.4, np.pi / 2 + (t - np.pi / 2) * 0.3
        hx, hy = c.blade(x, -0.005, t, L, width * r.uniform(0.7, 1.2), [v * k for v in foot], [v * k for v in tone], bend)
        if r.random() < heads and hy < 0.93:
            for j in range(9):
                a = t + bend + (0.45 if j % 2 else -0.45)
                c.leaf(hx + np.cos(t + bend) * j * 0.008, hy + np.sin(t + bend) * j * 0.008, a, 0.03, 0.006, vary(r, [v * k * 1.08 for v in tone]))
    return c.done()


def thistle():
    c = Cell(77)
    r = c.rng
    for layer in range(3):
        lit = 0.6 + 0.2 * layer
        for _ in range(7):
            x = 0.5 + r.normal(0, 0.05)
            pts = curve(x, 0, np.pi / 2 + r.normal(0, 0.24), r.uniform(0.5, 0.86), r.normal(0, 0.3), 26)
            stem = vary(r, [v * lit for v in (0.58, 0.50, 0.33)])
            c.stroke(pts, 0.005, 0.002, stem)
            for i in range(2, 25, 2):
                (x0, y0), (x1, y1) = pts[i], pts[i + 1]
                t = np.arctan2(y1 - y0, x1 - x0)
                side = 1 if i % 4 else -1
                c.leaf(x0, y0, t + side * r.uniform(0.5, 1.0), r.uniform(0.06, 0.13) * (1.2 - i / 26), 0.011, vary(r, [v * lit for v in (0.53, 0.49, 0.32)]), side * 0.5, 0, 5)
            for x1, y1 in (pts[-1], pts[-8]):
                if y1 > 0.9:
                    continue
                for a in np.linspace(0.1, np.pi - 0.1, 17):
                    c.leaf(x1, y1, a, r.uniform(0.035, 0.05), 0.0035, vary(r, [v * lit for v in (0.66, 0.55, 0.38)]))
    return c.done()


def twigs():
    """Bare, tangled, sun-killed brush."""
    c = Cell(83)
    r = c.rng

    def grow(x, y, t, L, w, lit):
        pts = curve(x, y, t, L, r.normal(0, 0.5), 7)
        c.stroke(pts, w, w * 0.6, vary(r, [v * lit for v in (0.50, 0.42, 0.31)]))
        if w > 0.0014:
            for _ in range(3):
                px, py = pts[r.integers(3, len(pts))]
                if 0.05 < px < 0.95 and py < 0.9:
                    grow(px, py, t + r.normal(0, 0.75), L * 0.66, w * 0.62, lit)

    for layer in range(3):
        for _ in range(9):
            grow(0.5 + r.normal(0, 0.08), 0, np.pi / 2 + r.normal(0, 0.55), r.uniform(0.2, 0.34), 0.0052, 0.6 + 0.2 * layer)
    return c.done()


if __name__ == "__main__":
    dry = [(0.80, 0.68, 0.43), (0.72, 0.60, 0.37), (0.86, 0.76, 0.53), (0.66, 0.55, 0.33)]
    green = [(0.50, 0.52, 0.26), (0.44, 0.47, 0.22), (0.60, 0.56, 0.31), (0.70, 0.62, 0.38)]
    wheat = [(0.82, 0.68, 0.40), (0.76, 0.61, 0.34), (0.88, 0.75, 0.48)]
    A = np.zeros((4 * CELL, 4 * CELL, 4), np.float32)

    def put(cell, col, row):
        h, w = cell.shape[:2]
        A[row * CELL : row * CELL + h, col * CELL : col * CELL + w] = cell

    put(sprig(1, 0.105, 0.0125, OLIVE, 9, 9), 0, 0)
    put(sprig(2, 0.115, 0.0125, OLIVE, 11, 8, 1.15), 1, 0)
    put(cypress(), 2, 0)
    put(acacia(), 3, 0)
    put(sprig(5, 0.082, 0.024, OAK, 10, 9, 1.0, 0.6, 3), 0, 1)
    put(sprig(6, 0.076, 0.023, OAK, 13, 8, 1.3, 0.6, 3), 1, 1)
    put(sprig(7, 0.04, 0.0105, SCRUB, 17, 13, 1.0, 0.3), 2, 1)
    put(twigs(), 3, 1)
    put(frond(8), 0, 2)
    put(frond(9, True), 2, 2)
    put(tuft(12, 120, 0.98, dry, (0.48, 0.39, 0.24), heads=0.05), 0, 3)
    put(tuft(13, 170, 0.62, green, (0.32, 0.30, 0.16), width=0.0050, lean=0.4, curl=0.8, spread=0.15), 1, 3)
    put(tuft(14, 110, 1.0, wheat, (0.56, 0.46, 0.25), heads=1.0, lean=0.09, curl=0.3, spread=0.22), 2, 3)
    put(thistle(), 3, 3)
    im = Image.fromarray(np.uint8(np.clip(A, 0, 1) * 255 + 0.5), "RGBA")
    im.save(OUT / "foliage.webp", quality=64, alpha_quality=60, method=6, exact=True)
    print((OUT / "foliage.webp").stat().st_size // 1024, "KB")
