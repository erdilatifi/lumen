#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

printf 'Deploys run every weekday at 10:00 UTC from the main branch.' > "$work/reply.txt"
export LUMEN_PROXY_TOKEN="proxy-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export LUMEN_UPSTREAM_API_KEY="upstream-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export OPENAI_API_KEY="$LUMEN_PROXY_TOKEN"
export OPENAI_BASE_URL=http://127.0.0.1:7794/v1

wait_for() {
  for _ in $(seq 1 150); do
    (exec 3<> "/dev/tcp/127.0.0.1/$1") 2> /dev/null && return 0
    sleep 0.1
  done
  echo "nothing listens on port $1" >&2
  return 1
}

"$lumen" ingest "$here/docs" --collection handbook > /dev/null
"$lumen" mock-llm --port 7793 --reply-file "$work/reply.txt" --delay-ms 0 > /dev/null 2>&1 &
mock=$!
"$lumen" proxy --port 7794 --upstream http://127.0.0.1:7793/v1 --collection handbook --mode annotate --assurance exact --on-not-found answer > "$work/proxy.log" 2>&1 &
proxy=$!
trap 'kill $mock $proxy 2> /dev/null; wait; rm -rf "$work"' EXIT
wait_for 7793
wait_for 7794

curl -fsS -D "$work/headers.txt" -H "authorization: Bearer $OPENAI_API_KEY" -H 'content-type: application/json' \
  -d '{"model":"m","messages":[{"role":"user","content":"When do deploys run every weekday from the main branch?"}]}' \
  "$OPENAI_BASE_URL/chat/completions" > "$work/curl.json"
grep -qi '^x-lumen-status: verified' "$work/headers.txt" || { cat "$work/headers.txt" "$work/curl.json" >&2; echo "curl reply was not verified" >&2; exit 1; }
grep -qi '^x-lumen-trace: ' "$work/headers.txt" || { cat "$work/headers.txt" >&2; echo "curl reply carried no trace" >&2; exit 1; }
grep -q 'deploys.md' "$work/curl.json" || { cat "$work/curl.json" >&2; echo "curl reply names no source" >&2; exit 1; }

cd "$root/python"
uv run --frozen python "$here/client.py"
node "$here/client.mjs"
echo "proxy-retrieval: ok"
