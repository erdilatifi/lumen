root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
lumen="${LUMEN_BIN:-$root/target/debug/lumen}"
[ -x "$lumen" ] || lumen="$lumen.exe"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/configs/pipelines" "$work/models"
printf 'name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n' > "$work/configs/pipelines/default.yaml"
export LUMEN_BIN="$lumen" LUMEN_CONFIGS_DIR="$work/configs" LUMEN_MODELS_DIR="$work/models" LUMEN_DATA_DIR="$work/data" LUMEN_PROFILE=lite
unset LUMEN_PIPELINE LUMEN_HOST
