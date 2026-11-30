#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

printf 'providers:\n  - name: mock\n    base_url: http://127.0.0.1:7781/v1\n    model: lumen-mock\n    local: true\n' > "$work/configs/providers.yaml"
printf 'Deploys run every weekday at 10:00 UTC from the main branch.' > "$work/reply.txt"

"$lumen" ingest "$here/docs" --collection quickstart
"$lumen" query "when do deploys run" --collection quickstart > "$work/query.txt"
grep -q "10:00 UTC" "$work/query.txt" || { cat "$work/query.txt" >&2; echo "query missed the deploy passage" >&2; exit 1; }

wait_for() {
  for _ in $(seq 1 150); do
    (exec 3<> "/dev/tcp/127.0.0.1/$1") 2> /dev/null && return 0
    sleep 0.1
  done
  echo "nothing listens on port $1" >&2
  return 1
}

"$lumen" mock-llm --port 7781 --reply-file "$work/reply.txt" --delay-ms 0 > /dev/null 2>&1 &
mock=$!
serve=""
trap 'kill $mock $serve 2> /dev/null; wait; rm -rf "$work"' EXIT
wait_for 7781
"$lumen" ask "when do deploys run every weekday from the main branch" --collection quickstart > "$work/ask.txt" 2>&1
grep -q "^verified .* generator mock/lumen-mock" "$work/ask.txt" || { cat "$work/ask.txt" >&2; echo "ask was not verified from the mock LLM" >&2; exit 1; }

"$lumen" serve --port 7782 > "$work/serve.log" 2>&1 &
serve=$!
wait_for 7782
curl -fsS http://127.0.0.1:7782/health > /dev/null
curl -fsS -H 'content-type: application/json' -d '{"collection":"quickstart","query":"when do deploys run"}' http://127.0.0.1:7782/v1/retrieve > "$work/retrieve.json"
grep -q "10:00 UTC" "$work/retrieve.json" || { cat "$work/retrieve.json" >&2; echo "retrieve missed the deploy passage" >&2; exit 1; }
echo "engine: ok"
