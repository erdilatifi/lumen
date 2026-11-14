# Lumen

A RAG engine in one binary that proves its answers and measures itself.

Lumen answers questions about your docs and code, links every sentence of the answer to the passage that supports it, declines to answer when the evidence is weak, and scores every change to its own pipeline before it ships. It runs on a laptop without a GPU: one Rust binary, SQLite, small ONNX models on the CPU, and any OpenAI-compatible LLM.

## What makes it different

1. **Span-anchored evaluation.** Gold evidence is a character span in the source document, not a chunk id, so every chunker and index variant is scored on the same ground truth (recall at a fixed token budget, context precision, MRR, nDCG, bootstrap intervals).
2. **Evidence-linked answers.** Each finished sentence is checked by a small NLI model while the answer streams. The client gets a verdict per sentence (supported, partial, unsupported) with the exact supporting sentence and its offsets.
3. **Calibrated abstention.** You set a target ("at most 5% of answered questions unsupported"); conformal risk control on a held-out split picks the threshold, and the risk–coverage curve is published in the Lab.
4. **The Observatory.** A 3D map of the index in embedding space that encodes real data: query replay through dense, keyword, fusion and packing; eval failures by region; a morph between two layouts. It has a 2D view and a table for everything it shows.
5. **A feedback flywheel.** Thumbs-down traces become eval cases with spans (`promote`), and a gap report clusters the questions the corpus cannot answer.

## Quickstart (lite profile)

Requirements: Rust 1.88+, about 1 GB of free RAM. Models (bge-small, a MiniLM reranker, a DeBERTa NLI verifier; all pinned) download on first use.

```
cargo build --release -p lumen-cli
./target/release/lumen ingest path/to/docs --collection docs
./target/release/lumen query "how do lifetimes work" --collection docs
./target/release/lumen mock-llm --port 7701 &
./target/release/lumen serve --port 7700
```

Open http://127.0.0.1:7700 after `pnpm --dir web build`, or run the web app in development with `pnpm --dir web dev`. Answers use the local extractive mock until you add a provider key to `.env` (copy `.env.example`). Collections default to `llm_policy: local_only`: nothing is sent to a hosted model unless you allow it per collection.

MCP: `lumen mcp` (stdio) or `/mcp` on the server. OpenAI-compatible: `/v1/chat/completions`.

Docker: `docker compose -f deploy/docker-compose.yml up --build`; add `--profile stack` for Qdrant or `--profile observability` for Prometheus.

## Replay demo

`pnpm --dir web build:replay` builds a static site that runs from recorded traces and projections in `web/public/replay` (written by `uv run lumen-lab export-replay`). No backend is needed.

## Results

All numbers live in `benchmarks/results/` and in the Lab. Read the data-source label on each one.

| What | Where | Data |
| --- | --- | --- |
| Retrieval leaderboard, 10 configurations | `rust-template-stage1.md` | template questions, which favour keyword search: a plumbing check, not a ranking of pipelines |
| Calibrated abstention | `rust-template-stage1-calibration.json` | template retrieval labels; answers not judged by an LLM |
| Verifier bake-off | `verifier-bakeoff-construction.md` | 100 claims labelled by construction, not by people |
| Latency per stage on a Ryzen 7 5700U | `benchmarks/latency/m1.json`, `docs/devlog/M1.md` | measured |
| Load test, 100 concurrent users: retrieve p95 91 ms at 1,148 req/s; full answers 7/s | `docs/devlog/M6.md` | measured on a GitHub runner, mock LLM |

Synthetic and human-labelled results need provider keys and a few hours of labelling; `docs/RUNBOOK.md` lists the exact commands.

## Positioning

Checked against well-known open-source RAG projects as of mid-2026 (RAGFlow, R2R, Kotaemon, Onyx, Verba) and evaluation libraries (Ragas, DeepEval). Those systems offer citations at the chunk level and evaluate with LLM judges over chunks or answers. Lumen's combination is narrower and different:

- evidence at the level of a sentence span, shared by evaluation, citations and the UI, and re-anchored when documents change;
- a live, local verifier per sentence that never blocks the token stream;
- an abstention threshold chosen by conformal risk control rather than a fixed score;
- a retrieval-debugging view in embedding space that replays real traces;
- one binary that runs on a 6 GB laptop.

It is not a document-parsing platform (no PDF or OCR pipeline), not multi-tenant, and not tuned for million-document corpora; `docs/scaling.md` is where that would go.

## Repository

| Path | What |
| --- | --- |
| `crates/` | `lumen-core` (types, text, spans), `lumen-store` (SQLite), `lumen-ingest`, `lumen-models` (ONNX), `lumen-llm`, `lumen-server` (HTTP, SSE, MCP), `lumen-cli` |
| `python/` | `lumen-lab`: test sets, staged experiments, quality gate, calibration, verifier bake-off, UMAP, replay export, parity; `notebooks/finetune-embedder.ipynb` for Kaggle |
| `web/` | React app with the Observatory |
| `configs/` | pipelines, prompts, providers |
| `benchmarks/` | pinned corpora, gate baseline, results, load test |
| `docs/` | ADRs, devlog per milestone, `RUNBOOK.md` |

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd python && uv sync && uv run pytest
cd web && pnpm install && pnpm test && pnpm lint
```

## Licence

Apache-2.0 (`LICENSE`).

The recorded demo in `web/public/replay` and the benchmark claims in `benchmarks/labels` contain text from [The Rust Programming Language](https://github.com/rust-lang/book) and [The Rust Reference](https://github.com/rust-lang/reference), both © the Rust Project Developers and licensed under MIT or Apache-2.0. Corpus B, [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk), is fetched at a pinned commit and not redistributed.
