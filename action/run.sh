#!/usr/bin/env bash
set -uo pipefail

bin="${LUMEN_BIN:?LUMEN_BIN is not set}"
input="${LUMEN_INPUT:?LUMEN_INPUT is not set}"
reports="${LUMEN_REPORTS:-reports.jsonl}"

"$bin" verify "$input" --assurance "${LUMEN_ASSURANCE:-standard}" --fail-on "${LUMEN_FAIL_ON:-unsupported_rate>0}" --out "$reports"
code=$?

summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
{
  echo "### Lumen verify"
  echo
  echo "| Request | Status | Supported | Partial | Uncertain | Unsupported | Contradicted |"
  echo "| --- | --- | --- | --- | --- | --- | --- |"
  if [ -s "$reports" ]; then
    jq -r '[input_line_number, (.status // "error"),
      ([.sentences[]? | select(.verdict == "supported")] | length),
      ([.sentences[]? | select(.verdict == "partial")] | length),
      ([.sentences[]? | select(.verdict == "uncertain")] | length),
      ([.sentences[]? | select(.verdict == "unsupported")] | length),
      ([.sentences[]? | select(.verdict == "contradicted")] | length)]
      | "| " + (map(tostring) | join(" | ")) + " |"' "$reports"
  fi
  echo
  echo "Exit code $code."
} >> "$summary"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "reports=$reports" >> "$GITHUB_OUTPUT"
  echo "exit-code=$code" >> "$GITHUB_OUTPUT"
fi
exit "$code"
