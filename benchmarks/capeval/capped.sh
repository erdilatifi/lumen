#!/usr/bin/env bash
set -euo pipefail
kept=$(mktemp)
export -p >"$kept"
exec sudo systemd-run --scope --quiet -p MemoryMax=5800M -p MemorySwapMax=0 -p AllowedCPUs=0-3 --uid="$(id -u)" --gid="$(id -g)" \
  bash -c 'source "$1"; rm "$1"; shift; exec "$@"' capped "$kept" "$@"
