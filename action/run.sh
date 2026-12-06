#!/usr/bin/env bash
set -uo pipefail

bin="${LUMEN_BIN:?LUMEN_BIN is not set}"
input="${LUMEN_INPUT:?LUMEN_INPUT is not set}"
reports="${LUMEN_REPORTS:-reports.jsonl}"

"$bin" verify "$input" --assurance "${LUMEN_ASSURANCE:-standard}" --fail-on "${LUMEN_FAIL_ON:-unsupported_rate>0}" --out "$reports"
code=$?

counts='s/.*"status":"([a-z_]+)","sentences":.*"summary":\{"supported":([0-9]+),"partial":([0-9]+),"unsupported":([0-9]+),"contradicted":([0-9]+),"uncertain":([0-9]+)\}.*/\1 | \2 | \3 | \6 | \4 | \5/p'
fallback='s/.*/error | 0 | 0 | 0 | 0 | 0/p'
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
{
  echo "### Lumen verify"
  echo
  echo "| Request | Status | Supported | Partial | Uncertain | Unsupported | Contradicted |"
  echo "| --- | --- | --- | --- | --- | --- | --- |"
  if [ -s "$reports" ]; then
    sed -nE -e "$counts" -e t -e "$fallback" "$reports" | awk '{ print "| " NR " | " $0 " |" }'
  fi
  echo
  echo "Exit code $code."
} >> "$summary"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "reports=$reports" >> "$GITHUB_OUTPUT"
  echo "exit-code=$code" >> "$GITHUB_OUTPUT"
fi
exit "$code"
