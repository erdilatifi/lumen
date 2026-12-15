#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

: "${LUMEN_UPSTREAM_API_KEY:?set LUMEN_UPSTREAM_API_KEY to the upstream key}"
upstream="${LANGCHAIN_UPSTREAM:-https://api.groq.com/openai/v1}"
model="${LANGCHAIN_MODEL:-openai/gpt-oss-120b}"
export LUMEN_PROXY_TOKEN="proxy-$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export PATH="$(dirname "$lumen"):$PATH"

"$lumen" proxy --port 7702 --upstream "$upstream" --model "$model" > "$work/proxy.log" 2>&1 &
proxy=$!
trap 'kill $proxy 2> /dev/null; wait; cat "$work/proxy.log"; rm -rf "$work"' EXIT
for _ in $(seq 1 100); do
  (exec 3<> /dev/tcp/127.0.0.1/7702) 2> /dev/null && break
  sleep 0.1
done

uv run --no-project --python 3.13 --with-requirements "$here/requirements.txt" python "$here/run_page.py"
