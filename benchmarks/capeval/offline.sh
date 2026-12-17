#!/usr/bin/env bash
set -euo pipefail
kept=$(mktemp)
export -p >"$kept"
exec sudo unshare -n bash -c '
  set -euo pipefail
  ip link set lo up
  uid=$1 gid=$2 kept=$3
  shift 3
  exec setpriv --reuid="$uid" --regid="$gid" --clear-groups bash -c '\''source "$1"; rm "$1"; shift; exec "$@"'\'' offline "$kept" "$@"
' offline "$(id -u)" "$(id -g)" "$kept" "$@"
