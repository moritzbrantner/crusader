#!/usr/bin/env bash
# Downloads the recordings of the motion build into the art cache: takes of the Carnegie Mellon
# motion capture database (free for research and commercial use, mocap.cs.cmu.edu; Bruce Hahne's
# BVH conversion). The Universal Animation Libraries 1 and 2 (CC0, Quaternius, quaternius.com)
# have no address to fetch them from: put UAL1_Standard.glb and UAL2_Standard.glb beside them.
set -euo pipefail
CACHE="${CRUSADER_ART_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/crusader-art}/motion"
RAW=https://raw.githubusercontent.com/una-dinosauria/cmu-mocap/09a07f54f3bbb58797325f009282d0b2048a2871/data
mkdir -p "$CACHE"
for take in 02_07 02_08 02_09 07_12 09_12 35_17 78_29 86_08; do
  out="$CACHE/$take.bvh"
  [[ -s "$out" ]] || curl -fsSL --retry 3 -o "$out" "$RAW/$(printf %03d "$((10#${take%%_*}))")/$take.bvh"
done
for library in UAL1_Standard.glb UAL2_Standard.glb; do
  [[ -s "$CACHE/$library" ]] || { echo "missing $CACHE/$library, see quaternius.com" >&2; exit 1; }
done
