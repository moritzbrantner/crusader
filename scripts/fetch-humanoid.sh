#!/usr/bin/env bash
# The old name of fetch-kits.sh; art/figures/pack.sh still sends people here for the horse's kit.
WITH_MOUNTS="${WITH_MOUNTS:-1}" exec "$(dirname "$0")/fetch-kits.sh" "$@"
