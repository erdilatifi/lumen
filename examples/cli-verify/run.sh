#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

"$lumen" verify "$here/answers.jsonl" --out "$work/reports.jsonl" --fail-on "contradicted>0"
statuses="$(sed -E 's/.*"verifier":\{[^}]*\},"status":"([a-z_]+)".*/\1/' "$work/reports.jsonl" | paste -sd, -)"
[ "$statuses" = "supported,unsupported" ] || { echo "statuses: $statuses" >&2; exit 1; }

code=0
"$lumen" verify "$here/answers.jsonl" --out "$work/again.jsonl" --fail-on "unsupported_rate>0" || code=$?
[ "$code" = 1 ] || { echo "--fail-on unsupported_rate>0 exited $code, expected 1" >&2; exit 1; }
echo "cli-verify: ok"
