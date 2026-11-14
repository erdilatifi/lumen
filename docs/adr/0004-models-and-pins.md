# 0004. CPU models through ONNX Runtime, pinned by revision

Status: accepted (M0)

## Context

Embedding, reranking and verification run inside the server on a laptop CPU. The plan asks for exact model pins.

## Decision

All models load through `ort` 2.0.0-rc.15 (ONNX Runtime 1.31) and `tokenizers` 0.22, as int8 exports, downloaded on first use from Hugging Face at a pinned commit into `~/.cache/lumen/models` (`LUMEN_MODELS_DIR` overrides).

| Role | Model | Repo @ revision |
| --- | --- | --- |
| Embedder (default) | bge-small-en-v1.5, 384-d, CLS pooling, query prefix | Xenova/bge-small-en-v1.5 @ ea104dac |
| Embedder (larger baseline) | bge-base-en-v1.5, 768-d | Xenova/bge-base-en-v1.5 @ 4d6cd88e |
| Reranker | ms-marco-MiniLM-L-6-v2 cross-encoder | Xenova/ms-marco-MiniLM-L-6-v2 @ a0914435 |
| Verifier candidate 1 | nli-deberta-v3-xsmall | Xenova/nli-deberta-v3-xsmall @ 2a4f614a |
| Verifier candidate 2 | nli-deberta-v3-small | Xenova/nli-deberta-v3-small @ 6bc2a55c |

`hash-384`, a deterministic feature-hashing embedder, and the `lexical` reranker and verifier exist for tests, CI and machines built without the `onnx` feature. They are labelled as such everywhere they appear.

`tokenizers` 1.0.0-rc.4 was evaluated and rejected for now: it is a rewrite with a new API and no stable release.

## Consequences

- No Python at serving time; one binary.
- The first run needs network access to download about 200 MB of models.
- A fine-tuned embedder is loaded with `embedder: onnx:<dir>` (a folder with `model.onnx` and `tokenizer.json`).
