#!/usr/bin/env bash
# Downloads the CC0 inputs of the figure build into the art cache: the MakeHuman base mesh with
# its landmarks, vertex weights and a few shape targets, and its skin texture. Everything
# else (skeleton, clothes, armour, arms, textures, animation) is made in this repository.
set -euo pipefail
CACHE="${CRUSADER_ART_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/crusader-art}"
RAW=https://raw.githubusercontent.com/makehumancommunity/makehuman/master/makehuman/data
mkdir -p "$CACHE/mh"
for f in 3dobjs/base.obj rigs/default_weights.mhw \
  targets/macrodetails/{caucasian,african,asian}-male-young.target targets/macrodetails/caucasian-male-old.target \
  targets/macrodetails/universal-male-young-{averagemuscle,maxmuscle}-averageweight.target \
  targets/macrodetails/proportions/male-young-maxmuscle-averageweight-idealproportions.target; do
  out="$CACHE/mh/$(basename "$f")"
  [[ -s "$out" ]] || curl -fsSL --retry 3 -o "$out" "$RAW/$f"
done
[[ -s "$CACHE/skins/middleage_lightskinned_male_diffuse.png" ]] || python3 "$(dirname "$0")/fetch_skins.py" "$CACHE/skins"
