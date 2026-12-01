#!/usr/bin/env bash
set -euo pipefail
path="${1:?usage: measure.sh install|wheel|image}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="${T7_OUT:-$PWD}"
runner="${T7_RUNNER:-$(uname -sm)}"
model=nli-deberta-v3-xsmall
verify="lumen pull $model >&2 && lumen verify /t7/answers.jsonl --out /tmp/reports.jsonl >&2 && cat /tmp/reports.jsonl"
mkdir -p "$out"
reports="$(mktemp)"
server=""
trap '[ -n "$server" ] && kill "$server"; rm -f "$reports"' EXIT

case "$path" in
  install)
    : "${LUMEN_DIST:?set LUMEN_DIST to the folder with the archives and SHA256SUMS.txt}"
    : "${LUMEN_VERSION:?set LUMEN_VERSION}"
    port="${T7_PORT:-8765}"
    python3 -m http.server "$port" --bind 127.0.0.1 --directory "$LUMEN_DIST" >/dev/null 2>&1 &
    server=$!
    docker pull -q ubuntu:24.04 >/dev/null
    run=(docker run --rm --network host -v "$here:/t7:ro" -v "$root/install.sh:/install.sh:ro"
      -e LUMEN_VERSION="$LUMEN_VERSION" -e LUMEN_DOWNLOAD_BASE="http://127.0.0.1:$port"
      ubuntu:24.04 sh -c "apt-get update -qq >&2 && apt-get install -y -qq curl ca-certificates >&2 && sh /install.sh >&2 && export PATH=\$HOME/.lumen/bin:\$PATH && $verify")
    ;;
  wheel)
    : "${LUMEN_WHEEL:?set LUMEN_WHEEL to the manylinux wheel}"
    wheel="$(cd "$(dirname "$LUMEN_WHEEL")" && pwd)/$(basename "$LUMEN_WHEEL")"
    docker pull -q python:3.11-slim >/dev/null
    run=(docker run --rm -v "$here:/t7:ro" -v "$wheel:/wheel/$(basename "$wheel"):ro"
      python:3.11-slim sh -c "pip install -q /wheel/*.whl >&2 && lumen() { python -m lumen_verify \"\$@\"; } && $verify")
    ;;
  image)
    : "${LUMEN_IMAGE:?set LUMEN_IMAGE to a local image tag}"
    run=(docker run --rm -v "$here:/t7:ro" --entrypoint sh "$LUMEN_IMAGE" -c "$verify")
    ;;
  *)
    echo "unknown path $path" >&2
    exit 2
    ;;
esac

start="$(date +%s.%N)"
"${run[@]}" >"$reports"
end="$(date +%s.%N)"

python3 - "$path" "$start" "$end" "$runner" "$reports" "$out/t7-$path.json" <<'PY'
import collections
import json
import sys

path, start, end, runner, reports, target = sys.argv[1:]
verdicts: collections.Counter[str] = collections.Counter()
with open(reports, encoding="utf-8") as lines:
    for line in lines:
        if line.strip():
            verdicts.update(s["verdict"] for s in json.loads(line)["sentences"])
if not verdicts["supported"]:
    sys.exit(f"t7 {path}: no supported sentence in the report")
result = {"path": path, "seconds": round(float(end) - float(start), 1), "runner": runner, "verdicts": dict(verdicts)}
with open(target, "w", encoding="utf-8") as file:
    json.dump(result, file)
print(json.dumps(result))
PY
