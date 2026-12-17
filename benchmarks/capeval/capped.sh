#!/usr/bin/env bash
set -euo pipefail
tier=lite
if [ "${1:-}" = "--tier" ]; then
  tier="${2:?--tier needs lite, standard, workstation or server}"
  shift 2
fi
case "$tier" in
  lite) memory=5800M; cpus=0-3 ;;
  standard) memory=9000M; cpus=0-3 ;;
  workstation) memory=20000M; cpus=0-7 ;;
  server) memory=40000M; cpus=0-15 ;;
  *) echo "unknown tier: $tier" >&2; exit 2 ;;
esac
kept=$(mktemp)
export -p >"$kept"
exec sudo systemd-run --scope --quiet -p MemoryMax="$memory" -p MemorySwapMax=0 -p AllowedCPUs="$cpus" --uid="$(id -u)" --gid="$(id -g)" \
  bash -c 'source "$1"; rm "$1"; shift; exec "$@"' capped "$kept" "$@"
