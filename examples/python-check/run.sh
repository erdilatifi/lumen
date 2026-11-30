#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../lib/lexical.sh"

cd "$root/sdk/python"
uv run --frozen python "$here/check.py"
