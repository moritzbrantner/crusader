#!/usr/bin/env bash
# Fetches the desktop game's kits from asset-tooling's public releases into
# crates/crusader-client/assets/kits: Tabor and young oaks, dead oaks (greyhaven-trees), juniper
# and hawthorn (woodland-bushes), limestone outcrops, blocks and scree (limestone-rocks), the
# houses' walls, windows and doors (sandstone-kit) and the camel archers' dromedary
# (levant-mounts). Each release is one tar; a local worldgen checkout that already fetched them is
# used first. Soldiers, horses and sounds are in the repository.
#
#   scripts/fetch-kits.sh
#   WITH_MOUNTS=1 scripts/fetch-kits.sh   # also greyhaven-mounts, which art/figures rebuilds the horse from
set -euo pipefail
cd "$(dirname "$0")/.."
# The browser game needs none of them.
[[ "${CRUSADER_WEB_ONLY:-0}" == 1 ]] && exit 0
REPO="moritzbrantner/asset-tooling"
KITS="${KIT_DEST:-crates/crusader-client/assets/kits}"
LOCAL_KITS="${WORLDGEN_KITS:-../worldgen/apps/web-three/public/kits}"
mkdir -p "$KITS"

get() { # kit release tar
  local kit="$1" base="https://github.com/$REPO/releases/download/$2" tar="$3" tmp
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

for kit in greyhaven-trees woodland-bushes limestone-rocks levant-mounts; do
  get "$kit" "$kit" "$kit.kit.tar"
done
get sandstone-kit sandstone-kit sandstone.kit.tar
if [[ "${WITH_MOUNTS:-0}" == 1 ]]; then
  get greyhaven-mounts mounts greyhaven.mounts.tar
fi
du -sh "$KITS"
