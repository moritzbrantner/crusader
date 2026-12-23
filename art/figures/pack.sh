#!/usr/bin/env bash
# Rebuilds every figure and its materials: art/figures/pack.sh
# Garments that were cut anew have to fall first: drape.sh.
# Needs Blender 5.3, Python with numpy and Pillow, and gltf-transform (npm i -g @gltf-transform/cli).
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../crates/crusader-client/assets/figures
./fetch.sh
python3 textures.py "$OUT"
blender -b --python-exit-code 1 --python build.py -- --out "$(realpath "$OUT")"
for f in "$OUT"/*.glb "$OUT"/arms/*.glb; do
  gltf-transform meshopt "$f" "$f" --level high >/dev/null
done
# The horse: the greyhaven kit's rig, gaits and tack with a new body (scripts/fetch-humanoid.sh gets the kit).
KIT=../../crates/crusader-client/assets/kits/greyhaven-mounts/scenes/greyhaven.mount.horse/default.gltf
TMP="$(mktemp -d)"
gltf-transform copy "$KIT" "$TMP/kit.glb" >/dev/null
blender -b --python-exit-code 1 --python horse.py -- "$TMP/kit.glb" "$TMP/horse.glb"
gltf-transform meshopt "$TMP/horse.glb" "$OUT/horse.glb" --level high >/dev/null
rm -rf "$TMP"
du -sh "$OUT"
