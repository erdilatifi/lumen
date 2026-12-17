#!/usr/bin/env bash
set -euo pipefail
exec sudo --preserve-env unshare -n bash -c '
  set -euo pipefail
  ip link set lo up
  uid=$1 gid=$2 path=$3 home=$4
  shift 4
  exec setpriv --reuid="$uid" --regid="$gid" --clear-groups env "PATH=$path" "HOME=$home" "$@"
' offline "$(id -u)" "$(id -g)" "$PATH" "$HOME" "$@"
