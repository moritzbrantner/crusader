#!/usr/bin/env bash
# Lets every garment that was cut anew fall on its wearer: art/figures/drape.sh [--only Knight,...]
# Needs Blender, an NVIDIA GPU and NeDO: NEDO names a directory with its checkout in src/ and its
# environment in env/ (asset-tooling's scripts/install-anatomical-humans.ts --cloth sets one up).
# CRUSADER_GPU_LOCK: a command that runs another while it has the machine's graphics card.
set -euo pipefail
cd "$(dirname "$0")"
NEDO="${NEDO:-${XDG_CACHE_HOME:-$HOME/.cache}/nedo}"
TMP="$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/crusader-drape.XXXX")"
trap 'rm -rf "$TMP"' EXIT
mkdir -p drapes
blender -b --python-exit-code 1 --python build.py -- --stage "$TMP" "$@" >"$TMP/log" 2>&1 || { tail -20 "$TMP/log"; exit 1; }
grep "^cut" "$TMP/log" || { echo "nothing to drape"; exit 0; }
${CRUSADER_GPU_LOCK:-} "$NEDO/env/bin/python" nedo.py "$NEDO/src" "$TMP" drapes
