"""Grades the CC0 sources to the Outremer palette and packs them for the browser.

Each layer becomes two WebP files: NAME.webp (albedo with cavity shading) and NAME_d.webp, a
grey strip of three squares side by side: normal x, normal y and height. Grey strips keep
normals out of WebP's subsampled chroma. manifest.json lists the layers in array order.

usage: python3 textures.py       (after fetch.py)
"""

import json
import os
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy.ndimage import gaussian_filter

HERE = Path(__file__).parent
CACHE = Path(
    os.environ.get("CRUSADER_ART_CACHE", Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "crusader-art")
)
OUT = HERE.parents[1] / "crates/crusader-client/assets/scenery"


def load(path, size, mode="RGB"):
    im = Image.open(path)
    if mode == "L" and im.mode.startswith("I"):
        a = np.asarray(im, np.float32)
        im = Image.fromarray(np.uint8(255 * (a - a.min()) / max(1, a.max() - a.min())))
    im = im.convert(mode).resize((size, size), Image.LANCZOS)
    return np.asarray(im, np.float32) / 255


def grade(rgb, tint, mix, contrast):
    """Moves the mean colour to `tint`, keeping `1 - mix` of the source's hue variation."""
    lum = rgb @ np.array([0.3, 0.59, 0.11], np.float32)
    # Take out the broad blotches: they are what makes a tiled ground look tiled.
    broad = gaussian_filter(lum, lum.shape[0] / 7, mode="wrap")
    flat = (lum - broad * 0.75 + broad.mean() * 0.75)[..., None]
    rgb = rgb * (flat / np.maximum(lum[..., None], 1e-3))
    tint = np.array(tint, np.float32)
    mean = rgb.reshape(-1, 3).mean(0)
    own = rgb * (tint / np.maximum(mean, 1e-3))
    mono = flat / flat.mean() * tint
    out = own * (1 - mix) + mono * mix
    out = tint * np.power(np.maximum(out / tint, 1e-3), contrast)
    return np.clip(out * (tint / out.reshape(-1, 3).mean(0)), 0, 1)


def save(name, rgb, nx, ny, h, quality):
    Image.fromarray(np.uint8(rgb * 255 + 0.5)).save(OUT / f"{name}.webp", quality=quality, method=6)
    strip = np.concatenate([nx, ny, h], 1)
    detail = Image.fromarray(np.uint8(np.clip(strip, 0, 1) * 255 + 0.5), "L")
    if rgb.shape[0] > 768:
        detail = detail.resize((3 * 768, 768), Image.LANCZOS)
    detail.save(
        OUT / f"{name}_d.webp", quality=quality - 30, method=6
    )


def spread(h):
    lo, hi = np.percentile(h, [1, 99])
    return np.clip((h - lo) / max(1e-3, hi - lo), 0, 1)


def noise(rng, size, fx, fy):
    """Tiling value noise with fx × fy cells."""
    grid = rng.random((fy, fx))
    big = np.pad(grid, 2, mode="wrap")
    y = np.arange(size) * fy / size + 2
    x = np.arange(size) * fx / size + 2
    yi, xi = y.astype(int), x.astype(int)
    fyy, fxx = y - yi, x - xi
    fyy, fxx = fyy * fyy * (3 - 2 * fyy), fxx * fxx * (3 - 2 * fxx)
    a = big[yi][:, xi] * (1 - fxx) + big[yi][:, xi + 1] * fxx
    b = big[yi + 1][:, xi] * (1 - fxx) + big[yi + 1][:, xi + 1] * fxx
    return a * (1 - fyy)[:, None] + b * fyy[:, None]


def timber(size):
    """A peeled, sun-bleached log: grain and drying cracks along v."""
    rng = np.random.default_rng(1187)
    v = np.arange(size) / size
    warp = (noise(rng, size, 4, 3) - 0.5) * 0.05 * size
    grain = sum(noise(rng, size, f, 3 + k) * w for k, (f, w) in enumerate([(24, 0.5), (64, 0.3), (170, 0.2)]))
    crack = np.zeros((size, size))
    for _ in range(46):
        x0, y0, n, depth = rng.random() * size, rng.random() * size, rng.uniform(0.12, 0.6) * size, rng.uniform(0.4, 1)
        for t in range(int(n)):
            taper = np.sin(np.pi * t / n)
            y = int(y0 + t) % size
            x = x0 + 2.5 * np.sin(t / 37 + x0) + 1.2 * np.sin(t / 11)
            for d in range(-3, 4):
                crack[y, int(x + d) % size] = max(crack[y, int(x + d) % size], depth * taper * np.exp(-d * d / (1.3 * size / 512)))
    idx = (np.arange(size)[None] + warp.astype(int)) % size
    rows = np.arange(size)[:, None]
    grain, crack = grain[rows, idx], gaussian_filter(crack, 0.6, mode="wrap")[rows, idx]
    knots = np.zeros((size, size))
    yy, xx = np.mgrid[0:size, 0:size]
    for _ in range(7):
        cx, cy, r = rng.random() * size, rng.random() * size, rng.uniform(6, 13) * size / 512
        dx = (xx - cx + size / 2) % size - size / 2
        dy = ((yy - cy + size / 2) % size - size / 2) / 1.7
        d = np.hypot(dx, dy) / r
        knots = np.maximum(knots, np.exp(-(d**2)) * (0.75 + 0.25 * np.cos(d * 9)))
    h = np.clip(grain * 0.6 + 0.2 + 0.2 * noise(rng, size, 200, 7) - crack * 0.9 - knots * 0.25, 0, 1)
    stain = noise(rng, size, 5, 4) * 0.6 + noise(rng, size, 13, 6) * 0.4
    fine = noise(rng, size, 230, 9) * 0.6 + noise(rng, size, 128, 22) * 0.4
    fine = fine[rows, idx]
    grey, warm = np.array([0.70, 0.62, 0.515]), np.array([0.60, 0.465, 0.325])
    rgb = grey * (1 - stain[..., None]) + warm * stain[..., None]
    rgb = rgb * (0.66 + 0.4 * grain[..., None] + 0.28 * (fine[..., None] - 0.5)) * (1 - 0.5 * crack[..., None]) * (1 - 0.45 * knots[..., None])
    smooth = gaussian_filter(h, 0.7, mode="wrap")
    k = 3.2
    dx = (np.roll(smooth, -1, 1) - np.roll(smooth, 1, 1)) * k
    dy = (np.roll(smooth, -1, 0) - np.roll(smooth, 1, 0)) * k
    n = np.sqrt(dx * dx + dy * dy + 1)
    del v
    return np.clip(rgb, 0, 1), 0.5 - 0.5 * dx / n, 0.5 + 0.5 * dy / n, h


def straw(size):
    """Cut straw lying mostly across the stack, thousands of overlapping stalks."""
    rng = np.random.default_rng(1191)
    k = 2
    n = size * k
    rgb = Image.new("RGB", (n, n), (92, 66, 32))
    h = Image.new("L", (n, n), 20)
    a, b = ImageDraw.Draw(rgb), ImageDraw.Draw(h)
    count = 9000
    for i in range(count):
        x, y = rng.random(2) * n
        t = rng.normal(0, 0.42) + (np.pi / 2 if rng.random() < 0.1 else 0)
        length = rng.uniform(40, 170) * k
        dx, dy = np.cos(t) * length / 2, np.sin(t) * length / 2
        up = i / count
        tone = (0.5 + 0.5 * up) * rng.uniform(0.78, 1.12)
        c = np.array([206, 168, 104]) * (1 - (s := rng.random() * 0.35)) + np.array([164, 120, 62]) * s
        c = tuple(int(v) for v in np.clip(c * tone, 0, 255))
        w = int(rng.uniform(1.4, 3.2) * k)
        for ox in (-n, 0, n):
            for oy in (-n, 0, n):
                if abs(x + ox - n / 2) > n / 2 + length or abs(y + oy - n / 2) > n / 2 + length:
                    continue
                line = [x + ox - dx, y + oy - dy, x + ox + dx, y + oy + dy]
                a.line(line, fill=c, width=w)
                b.line(line, fill=int(40 + 190 * up + rng.uniform(0, 20)), width=w)
    rgb = np.asarray(rgb.resize((size, size), Image.LANCZOS), np.float32) / 255
    h = np.asarray(h.resize((size, size), Image.LANCZOS), np.float32) / 255
    dx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 1.6
    dy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 1.6
    m = np.sqrt(dx * dx + dy * dy + 1)
    return rgb, 0.5 - 0.5 * dx / m, 0.5 + 0.5 * dy / m, h


def layer(spec, size, quality):
    name = spec["name"]
    if spec["from"] is None:
        save(name, *{"timber": timber, "straw": straw}[name](size), quality)
        return
    src = CACHE / spec["from"]
    rgb = load(src / "diff.jpg", size)
    if (src / "ao.jpg").exists():
        rgb = rgb * load(src / "ao.jpg", size, "L")[..., None] ** 0.7
    rgb = grade(rgb, spec["tint"], spec["mix"], spec["contrast"])
    nor = load(src / "nor.jpg", size)
    h = spread(load(src / "disp.jpg", size, "L")) if (src / "disp.jpg").exists() else spread(rgb.mean(2))
    save(name, rgb, nor[..., 0], nor[..., 1], h, quality)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    spec = json.loads((HERE / "sources.json").read_text())
    for s in spec["ground"]:
        layer(s, 1024, 72)
    for s in spec["surfaces"]:
        if s["size"]:
            layer(s, s["size"], 70 if s["size"] > 600 else 76)
    manifest = {
        k: [{"name": s["name"], "metres": s["metres"]} for s in spec[k]] for k in ("ground", "surfaces")
    }
    (OUT / "manifest.json").write_text(json.dumps(manifest))
    total = 0
    for f in sorted(OUT.glob("*.webp")):
        total += f.stat().st_size
        print(f"{f.stat().st_size / 1024:7.0f} KB  {f.name}")
    print(f"{total / 1e6:.2f} MB")
