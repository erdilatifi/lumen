#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

printf 'The Eiffel Tower is 330 metres tall. Bananas grow on the moon.' > "$work/reply.txt"
export LUMEN_PROXY_TOKEN="proxy-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export LUMEN_UPSTREAM_API_KEY="upstream-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export OPENAI_API_KEY="$LUMEN_PROXY_TOKEN"

"$lumen" mock-llm --port 7791 --reply-file "$work/reply.txt" --delay-ms 0 > /dev/null 2>&1 &
mock=$!
"$lumen" proxy --port 7792 --upstream http://127.0.0.1:7791/v1 --mode filter --assurance exact > /dev/null 2>&1 &
proxy=$!
trap 'kill $mock $proxy 2> /dev/null; wait; rm -rf "$work"' EXIT
for _ in $(seq 1 100); do
  (exec 3<> /dev/tcp/127.0.0.1/7792) 2> /dev/null && break
  sleep 0.1
done

cd "$root/python"
PROXY_URL=http://127.0.0.1:7792/v1 uv run --frozen python "$here/client.py"
