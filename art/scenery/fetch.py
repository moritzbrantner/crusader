"""Downloads the CC0 Poly Haven sources named in sources.json into a cache folder.

usage: python3 fetch.py [cache]      (default: $CRUSADER_ART_CACHE or ~/.cache/crusader-art)
"""

import json
import os
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).parent
CACHE = Path(
    sys.argv[1]
    if len(sys.argv) > 1
    else os.environ.get(
        "CRUSADER_ART_CACHE", Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "crusader-art"
    )
)
MAPS = {"diff": ("Diffuse", "jpg"), "nor": ("nor_gl", "jpg"), "disp": ("Displacement", "jpg"), "rough": ("Rough", "jpg"), "ao": ("AO", "jpg")}


def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "scenery-fetch"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def save(url, path):
    if path.exists():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_suffix(path.suffix + ".part")
    part.write_bytes(get(url))
    part.rename(path)


def files(name):
    listing = CACHE / name / "files.json"
    save(f"https://api.polyhaven.com/files/{name}", listing)
    return json.loads(listing.read_text())


def texture(name):
    f = files(name)
    for short, (key, ext) in MAPS.items():
        if key in f:
            save(f[key]["1k"][ext]["url"], CACHE / name / f"{short}.jpg")
        elif short in ("diff", "nor"):
            print("missing", key, "in", name, list(f))


def model(name):
    g = files(name)["gltf"]["1k"]["gltf"]
    save(g["url"], CACHE / name / "model.gltf")
    for rel, item in g["include"].items():
        save(item["url"], CACHE / name / rel)


if __name__ == "__main__":
    src = json.loads((HERE / "sources.json").read_text())
    names = sorted({t["from"] for k in ("ground", "surfaces") for t in src[k] if t["from"]})
    with ThreadPoolExecutor(6) as pool:
        list(pool.map(texture, names))
        list(pool.map(model, src["models"]))
    print("sources in", CACHE)
