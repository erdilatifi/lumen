#!/usr/bin/env bash
set -euo pipefail

subset="$1"
candidate="$2"
python="$PWD/.venv-aggrefact/bin/python"
tape="$RUNNER_TEMP/scores.jsonl"
control_configs="$RUNNER_TEMP/lumen-bin/configs"
candidate_configs="$RUNNER_TEMP/configs-candidate"

cp -r "$control_configs" "$candidate_configs"
sed -i "/^verify:/,/^[a-z]/s/^  model: .*/  model: $candidate/" "$candidate_configs/pipelines/default.yaml"
grep -A3 '^verify:' "$candidate_configs/pipelines/default.yaml"

score() {
  "$python" benchmarks/aggrefact/run.py --subset "$subset" --split dev --max-per-subset 100 --seed 0 \
    --systems lumen --time-budget-minutes 300 --out "shards/$1"
}

LUMEN_CONFIGS_DIR="$control_configs" LUMEN_SCORE_RECORD="$tape" score "control-default-$candidate"
for threads in 1 2 4; do
  LUMEN_CONFIGS_DIR="$candidate_configs" LUMEN_SCORE_REPLAY="$tape" LUMEN_ONNX_THREADS="$threads" \
    score "$candidate-t$threads"
done

"$python" - "$candidate" <<'EOF'
import json
import sys
from pathlib import Path

candidate = sys.argv[1]


def load(directory):
    [path] = Path("shards", directory).glob("*.json")
    shard = json.loads(path.read_text(encoding="utf-8"))
    return shard


control = load(f"control-default-{candidate}")
assert control["systems"]["lumen"]["verifier"]["backend"] == "nli-deberta-v3-xsmall", control["systems"]
paths = []
for threads in (1, 2, 4):
    shard = load(f"{candidate}-t{threads}")
    assert shard["systems"]["lumen"]["verifier"]["backend"] == candidate, shard["systems"]
    assert len(shard["records"]) == len(control["records"]), threads
    for a, b in zip(control["records"], shard["records"]):
        x, y = a["systems"]["lumen"], b["systems"]["lumen"]
        assert x["error"] is None and y["error"] is None, (a["i"], x["error"], y["error"])
        assert x["sentences"] == y["sentences"], ("different path", a["i"], threads)
print(f"{len(control['records'])} claims, identical sentence results at 1, 2 and 4 threads")
EOF
echo "tape lines: $(wc -l < "$tape")"
rm "$tape"
