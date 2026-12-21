#!/usr/bin/env bash
# Fetches the asset-tooling humanoid the soldiers are drawn as (the male Ranger figure's rig,
# its knight, soldier and monk outfits, the clip families the battle plays, its sockets and
# armour plates) and the arms they carry (humanoid-equipment) into
# crates/crusader-client/assets/humanoid. The releases are public and published file by file.
# A local mmorpg checkout that already fetched them (web/public/characters) is used first.
#
#   scripts/fetch-humanoid.sh [DEST]
set -euo pipefail
cd "$(dirname "$0")/.."
DEST="${1:-crates/crusader-client/assets/humanoid}"
LOCAL="${MMORPG_CHARACTERS:-../mmorpg/web/public/characters}"
REPO="moritzbrantner/asset-tooling"
mkdir -p "$DEST/figure" "$DEST/equipment"

get() { # release file dir
  local release="$1" file="$2" dir="$3" local_dir="$4"
  [[ -s "$dir/$file" ]] && return 0
  if [[ -s "$LOCAL/$local_dir/$file" ]]; then
    cp "$LOCAL/$local_dir/$file" "$dir/$file"
  else
    curl --fail --location --silent --show-error --retry 3 --max-time 120 \
      --output "$dir/$file" "https://github.com/$REPO/releases/download/$release/$file"
  fi
}

FIG=humanoid-ranger-male
FIGDIR=humanoid.ranger.male
for outfit in knight knight.skin.light soldier soldier.skin.light monk monk.skin.light class.warden; do
  for ext in gltf bin; do
    get "$FIG" "humanoid.ranger.male.outfit.$outfit.$ext" "$DEST/figure" "$FIGDIR"
  done
done
for family in base combat sword strike defend bow-upper crossbow hit ready guard raid ride; do
  get "$FIG" "humanoid.ranger.male.clips.$family.glb" "$DEST/figure" "$FIGDIR"
done
get "$FIG" "humanoid.ranger.male.default.humanoid-sockets.json" "$DEST/figure" "$FIGDIR"
for armour in armor.knight.default armor.soldier.default; do
  for ext in gltf bin; do
    get "$FIG" "$armour.$ext" "$DEST/figure" "$FIGDIR"
  done
done
# Every texture the outfits name.
for tex in $(grep -ho 'tex-[0-9a-f]*\.ktx2' "$DEST"/figure/*.gltf | sort -u); do
  get "$FIG" "$tex" "$DEST/figure" "$FIGDIR"
done

EQ=humanoid-equipment
EQDIR=humanoid.equipment
for item in sword.arming sword.falchion sword.sabre sword.great spear.leaf axe.bearded dagger.plain \
  shield.kite shield.round crossbow bow.short arrow quiver.back helm.ironcrest; do
  for ext in gltf bin humanoid-item.json; do
    get "$EQ" "equipment.$item.default.$ext" "$DEST/equipment" "$EQDIR"
  done
done
for tex in $(grep -ho 'tex-[0-9a-f]*\.ktx2' "$DEST"/equipment/*.gltf | sort -u); do
  get "$EQ" "$tex" "$DEST/equipment" "$EQDIR"
done
du -sh "$DEST"

# The scenery kits: Tabor and young oaks, dead oaks (greyhaven-trees), juniper and hawthorn
# (woodland-bushes), limestone outcrops, blocks and scree (limestone-rocks). Each release is
# one tar; a local worldgen checkout that already fetched them is used first.
KITS="${KIT_DEST:-crates/crusader-client/assets/kits}"
LOCAL_KITS="${WORLDGEN_KITS:-../worldgen/apps/web-three/public/kits}"
mkdir -p "$KITS"
for pair in greyhaven-trees:greyhaven-trees.kit.tar woodland-bushes:woodland-bushes.kit.tar limestone-rocks:limestone-rocks.kit.tar sandstone-kit:sandstone.kit.tar; do
  kit="${pair%%:*}"
  if [[ "${CRUSADER_WEB_ONLY:-0}" == 1 && "$kit" != greyhaven-trees ]]; then continue; fi
  tar="${pair#*:}"
  [[ -s "$KITS/$kit/manifest.json" ]] && continue
  if [[ -s "$LOCAL_KITS/$kit/manifest.json" ]]; then
    cp -r "$LOCAL_KITS/$kit" "$KITS/$kit"
    continue
  fi
  tmp="$(mktemp -d)"
  base="https://github.com/$REPO/releases/download/$kit"
  curl -fsSL --retry 3 --max-time 300 -o "$tmp/kit.tar" "$base/$tar"
  curl -fsSL --retry 3 -o "$tmp/kit.tar.sha256" "$base/$tar.sha256"
  [[ "$(cut -d' ' -f1 "$tmp/kit.tar.sha256")" == "$(sha256sum "$tmp/kit.tar" | cut -d' ' -f1)" ]] || { echo "$tar: checksum mismatch" >&2; exit 1; }
  mkdir -p "$KITS/$kit"
  tar -xf "$tmp/kit.tar" -C "$KITS/$kit" --no-same-owner --no-same-permissions
  rm -rf "$tmp"
done
du -sh "$KITS"

# The warhorse (greyhaven mounts: rig, gaits, tack, saddle socket) and its descriptor.
MOUNTS="$KITS/greyhaven-mounts"
if [[ ! -s "$MOUNTS/manifest.json" ]]; then
  tmp="$(mktemp -d)"
  base="https://github.com/$REPO/releases/download/mounts"
  curl -fsSL --retry 3 --max-time 300 -o "$tmp/kit.tar" "$base/greyhaven.mounts.tar"
  curl -fsSL --retry 3 -o "$tmp/kit.tar.sha256" "$base/greyhaven.mounts.tar.sha256"
  [[ "$(cut -d' ' -f1 "$tmp/kit.tar.sha256")" == "$(sha256sum "$tmp/kit.tar" | cut -d' ' -f1)" ]] || { echo "greyhaven.mounts.tar: checksum mismatch" >&2; exit 1; }
  mkdir -p "$MOUNTS"
  tar -xf "$tmp/kit.tar" -C "$MOUNTS" --no-same-owner --no-same-permissions
  curl -fsSL --retry 3 -o "$MOUNTS/descriptor.json" "$base/greyhaven.mounts.descriptor.json"
  rm -rf "$tmp"
fi
