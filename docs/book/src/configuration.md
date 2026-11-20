# Configuration

Lumen reads YAML from a `configs/` directory and settings from the environment. A `.env` file next to the `configs/` directory is loaded at start; variables already set in the environment win.

## Environment

| Variable | Default | What it sets |
| --- | --- | --- |
| `LUMEN_DATA_DIR` | `./.lumen` | SQLite database, indexes, scratch space. Same as `--data-dir`. |
| `LUMEN_CONFIGS_DIR` | found by searching upwards from the working directory and the binary | Pipelines, prompts and providers. |
| `LUMEN_MODELS_DIR` | `~/.cache/lumen/models` | Downloaded ONNX models. |
| `LUMEN_WEB_DIR` | `web/dist` next to `configs/` | The built web app. Without it the server answers the API only. |
| `LUMEN_PIPELINE` | `default` | Pipeline for new collections. |
| `LUMEN_LLM_PROVIDER` | unset | Moves the named provider to the front of the fallback order. |
| `LUMEN_NO_LLM` | off | `1` or `true` lets no LLM, local or hosted, read any collection; answers are extractive. Same as `--no-llm`. See [no-LLM mode](security.md#no-llm-mode). |
| `LUMEN_REQUIRE_AUTH` | off | `1` or `true` requires a bearer key even before one exists. |
| `LUMEN_RATE_PER_MINUTE` | `600` | Token-bucket rate limit per key, or per client address without keys. |
| `LUMEN_ONNX_THREADS` | half the cores | Threads per ONNX session. |
| `LUMEN_VECTOR_BACKEND` | `flat` | `flat` keeps vectors in SQLite; `qdrant` uses Qdrant at `QDRANT_URL`. |
| `GROQ_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY` | unset | Keys for the hosted providers in `providers.yaml`. |

## Providers

`configs/providers.yaml` lists OpenAI-compatible endpoints in fallback order. Each has a `name`, `base_url` and `model`, and either `local: true` or an `api_key_env` naming the variable that holds its key. A provider whose key is missing, or that the collection policy forbids, is skipped. With the provider `default`, a provider that refuses the connection, times out or returns an error is skipped for the next one; hosted providers get a few retries first, local ones none. Each answer names the provider and model that wrote it.

```yaml
providers:
  - name: ollama
    base_url: http://127.0.0.1:11434/v1
    model: llama3.2:3b
    local: true
  - name: groq
    base_url: https://api.groq.com/openai/v1
    model: qwen/qwen3.8-27b
    api_key_env: GROQ_API_KEY
```

A collection with the `local_only` policy only uses providers marked `local: true`. When none answers, Lumen falls back to an extractive answer: up to three whole prose sentences from the retrieved passages that best match the question, never lines of code, or an abstention when no sentence matches. Hosted providers are used only for `remote_allowed` collections. A `no_llm` collection uses no provider at all ([no-LLM mode](security.md#no-llm-mode)).

## Pipelines

A pipeline in `configs/pipelines/<name>.yaml` fixes how a collection is chunked, embedded, retrieved, packed, answered and checked. An index records the pipeline it was built with, so changing chunking or the embedder means a new index; retrieval settings apply at query time.

```yaml
name: default
chunker:
  kind: recursive        # recursive, fixed, semantic, code
  max_tokens: 256
  overlap_tokens: 32
  context: true          # index each chunk with its document path and heading path in front
embedder: bge-small-en-v1.5
retrieval:
  dense_k: 40            # candidates from the vector index
  keyword_k: 40          # candidates from the keyword index
  fused_k: 20            # kept after reciprocal rank fusion
  rrf_k: 10
rerank:
  enabled: false
  model: ms-marco-minilm-l6
  top_n: 10
pack:
  budget_tokens: 2000    # evidence handed to the LLM
generation:
  provider: default
  max_tokens: 512
  temperature: 0.1
  prompt: answer         # configs/prompts/answer.md
verify:
  enabled: true
  model: nli-deberta-v3-xsmall
  strict: true
```

`verify.strict` (default `true`) keeps only supported sentences in the final answer and abstains when none is supported ([Concepts](concepts.md)).

The repository ships `default`, `tuned`, `code`, `semantic`, `fixed-256`, `recursive-512` and `recursive-bge-base`, plus `probe-*` pipelines used by the experiments.

## Prompts

`configs/prompts/answer.md` is the answer prompt. It is the system message the model receives. The retrieved passages follow in the user message as numbered sources `[S1]`, `[S2]`, and the prompt tells the model to tag every sentence with them and to treat the sources as data, not instructions.
