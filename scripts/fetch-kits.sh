#!/usr/bin/env bash
# Puts the desktop game's kits into crates/crusader-client/assets/kits. The camel archers' dromedary is the
# game's own and is copied from assets/kits. The others are shared with other games and come from the
# releases of moenarch-games/kit-nature and kit-places: Tabor and young oaks, dead oaks (greyhaven-trees), juniper and hawthorn (woodland-bushes), limestone outcrops, blocks and scree (limestone-rocks) and the
# houses' walls, windows and doors (sandstone-kit). Each release is one tar; a local worldgen checkout
# that already fetched them is used first. Soldiers, horses and sounds are in the repository.
#
#   scripts/fetch-kits.sh
#   WITH_MOUNTS=1 scripts/fetch-kits.sh   # also greyhaven-mounts, which art/figures rebuilds the horse from
set -euo pipefail
cd "$(dirname "$0")/.."
# The browser game needs none of them.
[[ "${CRUSADER_WEB_ONLY:-0}" == 1 ]] && exit 0
KITS="${KIT_DEST:-crates/crusader-client/assets/kits}"
LOCAL_KITS="${WORLDGEN_KITS:-../worldgen/apps/web-three/public/kits}"
mkdir -p "$KITS"

get() { # kit repository release tar
  local kit="$1" base="https://github.com/$2/releases/download/$3" tar="$4" tmp
  [[ -s "$KITS/$kit/manifest.json" ]] && return 0
  if [[ -s "$LOCAL_KITS/$kit/manifest.json" ]]; then
    cp -r "$LOCAL_KITS/$kit" "$KITS/$kit"
    return 0
  fi
  tmp="$(mktemp -d)"
  curl -fsSL --retry 3 --max-time 300 -o "$tmp/kit.tar" "$base/$tar"
  curl -fsSL --retry 3 -o "$tmp/kit.tar.sha256" "$base/$tar.sha256"
  [[ "$(cut -d' ' -f1 "$tmp/kit.tar.sha256")" == "$(sha256sum "$tmp/kit.tar" | cut -d' ' -f1)" ]] || {
    echo "$tar: checksum mismatch" >&2
    exit 1
  }
  mkdir -p "$KITS/$kit"
  tar -xf "$tmp/kit.tar" -C "$KITS/$kit" --no-same-owner --no-same-permissions
  rm -rf "$tmp"
}

rm -rf "$KITS/levant-mounts"
cp -r assets/kits/levant-mounts "$KITS/"
for kit in greyhaven-trees woodland-bushes limestone-rocks; do
  get "$kit" moenarch-games/kit-nature "$kit" "$kit.kit.tar"
done
get sandstone-kit moenarch-games/kit-places sandstone-kit sandstone.kit.tar
if [[ "${WITH_MOUNTS:-0}" == 1 ]]; then
  get greyhaven-mounts moritzbrantner/asset-tooling mounts greyhaven.mounts.tar
fi
du -sh "$KITS"
