#!/usr/bin/env bash
set -euo pipefail
exec sudo --preserve-env systemd-run --scope --quiet -p MemoryMax=5800M -p MemorySwapMax=0 -p AllowedCPUs=0-3 --uid="$(id -u)" --gid="$(id -g)" env "PATH=$PATH" "HOME=$HOME" "$@"
