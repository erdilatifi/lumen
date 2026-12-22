#!/usr/bin/env bash
set -euo pipefail

case "$1" in
  qwen3-8b)
    source=Qwen/Qwen3-8B-GGUF/resolve/7c41481f57cb95916b40956ab2f0b139b296d974/Qwen3-8B-Q4_K_M.gguf
    sha256=d98cdcbd03e17ce47681435b5150e34c1417f50b5c0019dd560e4882c5745785
    ;;
  qwen3-4b)
    source=Qwen/Qwen3-4B-GGUF/resolve/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf
    sha256=7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5
    ;;
  *)
    echo "unknown model: $1" >&2
    exit 1
    ;;
esac

work="$RUNNER_TEMP/llama"
mkdir -p "$work/bin"
archive="llama-$LLAMA_CPP-bin-ubuntu-x64.tar.gz"
fetch() { curl -fsSL --retry 5 --retry-all-errors -o "$2" "$1"; }

fetch "https://github.com/ggml-org/llama.cpp/releases/download/$LLAMA_CPP/$archive" "$work/$archive"
echo "$LLAMA_CPP_SHA256  $work/$archive" | sha256sum -c -
tar -xzf "$work/$archive" -C "$work/bin"
server=$(find "$work/bin" -name llama-server -type f)

fetch "https://huggingface.co/$source" "$work/model.gguf"
echo "$sha256  $work/model.gguf" | sha256sum -c -

env -u HF_TOKEN nohup "$server" -m "$work/model.gguf" --host 127.0.0.1 --port 8080 \
  -c 16384 -np 1 -t "$(nproc)" --jinja --reasoning-budget 0 --no-webui > "$work/server.log" 2>&1 &

for _ in $(seq 180); do
  curl -sf http://127.0.0.1:8080/health > /dev/null && exit 0
  sleep 1
done
tail -n 50 "$work/server.log" >&2
exit 1
