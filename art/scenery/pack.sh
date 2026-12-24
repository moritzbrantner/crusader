#!/usr/bin/env bash
# Quantises and meshopt-compresses the raw kit into assets/scenery/kit.glb.
# Needs glTF-Transform 4.5: GLTF_TRANSFORM="npx @gltf-transform/cli@4.5.1" by default.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
raw="${CRUSADER_KIT_RAW:-${CRUSADER_ART_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/crusader-art}/kit.raw.glb}"
out="$here/../../crates/crusader-client/assets/scenery/kit.glb"
gt="${GLTF_TRANSFORM:-npx --yes @gltf-transform/cli@4.5.1}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
$gt quantize "$raw" "$tmp/q.glb" --quantize-position 13 --quantize-texcoord 15 --quantize-normal 8 >/dev/null
$gt meshopt "$tmp/q.glb" "$out" --level high >/dev/null
ls -l "$out"
