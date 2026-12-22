#!/usr/bin/env bash
set -euo pipefail
tier="${1:?usage: enveloped.sh <tier> <kind> <record.json> <command...>}"
kind="${2:?a record kind}"
record="${3:?a record path}"
shift 3
status=0
"$(dirname "$0")/../capeval/capped.sh" --tier "$tier" "$@" || status=$?
if [ "$status" -eq 137 ]; then
  mkdir -p "$(dirname "$record")"
  printf '{"kind": "%s", "tier": "%s", "does_not_fit": "killed at the memory limit of the %s envelope"}\n' "$kind" "$tier" "$tier" >"$record"
  exit 0
fi
exit "$status"
