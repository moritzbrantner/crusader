#!/usr/bin/env python3
"""Imports the ground, wall and rock surfaces the game draws from asset-tooling's canonical
Poly Haven sets (CC0) into crates/crusader-client/assets/textures, resized for the game.

    python3 scripts/import-textures.py [ASSET_TOOLING_DIR]

ASSET_TOOLING_DIR defaults to ../asset-tooling next to this repository. Colour maps keep a
height in alpha where the set has a displacement map (the terrain's hex tiling blends by it).
"""

import glob
import os
import sys

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SOURCE = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(ROOT), "asset-tooling")
OUT = os.path.join(ROOT, "crates", "crusader-client", "assets", "textures")

# name in the game: (Poly Haven set, size)
SETS = {
    "sand": ("sand-01", 1024),
    "trail": ("rocky-trail", 1024),
    "scree": ("rocks-ground-02", 1024),
    "rock": ("rock-face-03", 1024),
    "grass": ("forrest-ground-01", 1024),
    "drygrass": ("forest-leaves-02", 1024),
    "mud": ("brown-mud-02", 1024),
    "boulder": ("rock-boulder-dry", 1024),
    "ashlar": ("japanese-stone-wall", 1024),
    "rubble": ("broken-wall", 1024),
    "planks": ("old-planks-02", 512),
    "tiles": ("stone-tiles-02", 512),
}


def find(set_name, kind):
    hits = glob.glob(os.path.join(SOURCE, "assets", "canonical", f"poly-haven.{set_name}-{kind}-*-jpg", "*.jpg"))
    return hits[0] if hits else None


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, (set_name, size) in SETS.items():
        diff = find(set_name, "diff")
        if not diff:
            print(f"missing {set_name}", file=sys.stderr)
            continue
        color = Image.open(diff).convert("RGB").resize((size, size), Image.LANCZOS)
        color.save(os.path.join(OUT, f"{name}.jpg"), quality=88)
        stale = os.path.join(OUT, f"{name}.png")
        if os.path.exists(stale):
            os.remove(stale)
        disp = find(set_name, "disp")
        if disp:
            # The height, for the terrain's height-weighted hex tiling (the game puts it in alpha).
            height = Image.open(disp).convert("L").resize((size // 2, size // 2), Image.LANCZOS)
            height.save(os.path.join(OUT, f"{name}_h.jpg"), quality=85)
        normal = find(set_name, "nor-gl")
        if normal:
            Image.open(normal).convert("RGB").resize((size, size), Image.LANCZOS).save(
                os.path.join(OUT, f"{name}_n.jpg"), quality=90
            )
        print(f"{name}: {set_name}")
    with open(os.path.join(OUT, "LICENSE.md"), "w") as f:
        f.write(
            "Surfaces from Poly Haven (https://polyhaven.com), CC0, imported from asset-tooling's\n"
            "canonical sets by scripts/import-textures.py:\n\n"
            + "".join(f"- {name}: {set_name}\n" for name, (set_name, _) in SETS.items())
        )


if __name__ == "__main__":
    main()
