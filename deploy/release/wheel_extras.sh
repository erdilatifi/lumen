#!/usr/bin/env bash
set -euo pipefail

wheel="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
python="$2"
root="$(cd "$(dirname "$0")/../.." && pwd)"
sdk="$root/sdk/python"
work="$(mktemp -d)"
export RAGAS_DO_NOT_TRACK=true DEEPEVAL_TELEMETRY_OPT_OUT=YES

run_extra() {
  local extra="$1"
  echo "== $extra on Python $python"
  venv="$work/$extra"
  selected=()
  spec="$wheel"
  tests=("$sdk/tests/test_docs_examples.py")
  if [ "$extra" = base ]; then
    tests+=("$sdk/tests/test_check.py" "$sdk/tests/test_grounding.py" "$sdk/tests/test_pytest_plugin.py")
  else
    selected=(--extra "$extra")
    spec="lumen-verify[$extra] @ file://$wheel"
    tests+=("$sdk/tests/test_$extra.py")
  fi
  uv venv -q --python "$python" "$venv"
  (cd "$sdk" && uv export -q --frozen --no-emit-project --no-hashes ${selected[@]+"${selected[@]}"} -o "$work/$extra.txt")
  uv pip install -q --python "$venv" -r "$work/$extra.txt"
  uv pip install -q --python "$venv" "$spec"
  (
    cd "$work"
    bundled="$("$venv/bin/python" -c 'from lumen_verify._sidecar import binary; print(binary())')"
    case "$bundled" in
      "$venv"/*/site-packages/lumen_verify/bin/*) ;;
      *) echo "the tests would not use the installed wheel: $bundled" >&2; exit 1 ;;
    esac
    required="$extra"
    [ "$extra" = base ] && required=""
    LUMEN_BIN="$bundled" LUMEN_REQUIRE_EXTRAS="$required" \
      "$venv/bin/pytest" -q -rs -p no:cacheprovider "${tests[@]}"
  )
}

failed=()
for extra in base langchain llamaindex haystack ragas deepeval; do
  case "$python/$extra" in
    3.9/langchain | 3.9/llamaindex | 3.9/haystack | 3.9/deepeval)
      echo "== $extra needs Python 3.10, skipped on $python"
      continue
      ;;
  esac
  set +e
  (
    set -e
    run_extra "$extra"
  )
  status=$?
  set -e
  [ "$status" -eq 0 ] || failed+=("$extra")
done

if [ "${#failed[@]}" -gt 0 ]; then
  echo "failed on Python $python: ${failed[*]}" >&2
  exit 1
fi
