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
export CAPEVAL_CAPPED=1
kept=$(mktemp)
export -p >"$kept"
unit="capeval-$$-$RANDOM"
started=$(date +%s)
status=0
sudo systemd-run --scope --quiet --unit="$unit" -p MemoryMax="$memory" -p MemorySwapMax=0 -p OOMPolicy=continue \
  -p AllowedCPUs="$cpus" --uid="$(id -u)" --gid="$(id -g)" \
  bash -c 'source "$1"; rm "$1"; shift; exec "$@"' capped "$kept" "$@" || status=$?
sudo journalctl --sync || true
{
  echo "[capped] $unit.scope tier=$tier MemoryMax=$memory exit=$status"
  sudo journalctl --no-pager -o cat -u "$unit.scope" | sed 's/^/[capped] /' || true
  sudo journalctl --no-pager -k -o cat --since "@$started" | grep -iE 'out of memory|oom-kill|killed process' | sed 's/^/[capped] kernel: /' || true
} >&2
exit "$status"
