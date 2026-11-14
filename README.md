# Lumen

Ask questions about your own documents and code, and get answers you can check.

Lumen is a question-answering engine you run on your own laptop. Point it at PDFs, a folder of docs, a git repository or a few web pages, then ask in plain language. Every sentence of the answer links to the exact passage it came from. Each sentence is checked against that passage while the answer streams. When the evidence is too weak, Lumen says so instead of guessing.

It runs without a GPU: one Rust binary, SQLite, small CPU models, and any OpenAI-compatible LLM. With no LLM at all, it still answers by quoting the best sources.

## Who it is for

- **Developers and small teams with docs that nobody can find things in**, such as internal handbooks, runbooks, design notes, a library's documentation or a codebase. Lumen answers with citations to the line, so a teammate can trust the answer or click through and read the source.
- **Anyone whose documents must stay private.** Collections are `local_only` by default, so nothing leaves the machine. Hosted models are an opt-in per collection.
- **People building or tuning a RAG system.** The Lab scores retrieval against gold evidence spans, compares chunkers, embedders and rerankers, and calibrates when to abstain. The Observatory shows why a question found, or missed, its evidence.
- **AI assistant users.** `lumen mcp` gives Claude Desktop, Cursor and other MCP clients a search tool that returns checked, cited passages from your docs.

## How it helps

| Problem | What Lumen does |
| --- | --- |
| Chatbots over docs make things up | Every answer sentence is verified against its source by a local NLI model; unsupported sentences are marked, and weak evidence leads to "I don't know" |
| You cannot tell why an answer is wrong | Each answer has a trace: what dense and keyword search found, how fusion ranked it, what fitted the context budget. The Observatory replays it in 3D |
| Changing the pipeline is guesswork | The Lab measures recall, MRR and abstention on a test set, with confidence intervals, before you switch |
| Answers live in PDFs, wikis and repos | Drop PDFs or whole folders in the browser, point at a git repository, or list web pages; unchanged files are skipped on re-ingest |
| Private data cannot go to a cloud API | Local-only policy by default, local models, and an extractive fallback that needs no LLM |

## Use it in five minutes

Requirements: Rust 1.88+, Node 20+ with pnpm, about 1 GB of free RAM. The small models download on first use.

```
cargo build --release -p lumen-cli
pnpm --dir web install && pnpm --dir web build
./target/release/lumen serve --port 7700
```

1. Open http://127.0.0.1:7700.
2. **Corpus** → create a collection → **Ingest** → drop files or a folder onto the page (PDF, Markdown, HTML, text and source code), or give a server path, a git URL or web pages.
3. **Ask** a question. Click a citation to open the source passage; open **Trace** to see how the answer was found.

From the terminal the same flow is `lumen ingest <path> --collection docs` and `lumen query "..." --collection docs`.

Answers use the extractive fallback until you add an LLM. Copy `.env.example` to `.env` and add a free Groq, Gemini or OpenRouter key, or run `lumen mock-llm --port 7701` for an offline stand-in. To let a collection use a hosted model, set it to `remote_allowed` in Settings.

Other ways in: `lumen mcp` (stdio) or `/mcp` on the server for MCP clients; `/v1/chat/completions` for OpenAI-compatible tools; `docker compose -f deploy/docker-compose.yml up --build` for Docker (`--profile stack` adds Qdrant, `--profile observability` adds Prometheus).

## What is inside

1. **Evidence-linked answers.** Each finished sentence is checked by a small NLI model while the answer streams. The client gets a verdict per sentence (supported, partial or unsupported), with the exact supporting sentence and its offsets.
2. **Calibrated abstention.** You set a target, for example "at most 5% of answered questions unsupported". Conformal risk control on a held-out split then picks the threshold, and the Lab publishes the risk–coverage curve.
3. **Span-anchored evaluation.** Gold evidence is a character span in the source document, not a chunk id. Every chunker and index variant is therefore scored on the same ground truth: recall at a fixed token budget, context precision, MRR, nDCG and bootstrap intervals.
4. **The Observatory.** A 3D map of the index in embedding space, drawn from real vectors:
   - Each chunk is a cell, linked to its nearest neighbours.
   - Query replay shows a question travelling through dense search, keyword search, fusion and packing.
   - The eval overlay shows where retrieval misses, by region.
   - A morph moves between two layouts.

   Everything it shows is also available as a 2D view and a table.
5. **A feedback loop.** Thumbs-down answers become test cases with evidence spans (`promote`), and a gap report clusters the questions your documents cannot answer.

## Limits

- PDFs are read for their text layer only: scanned pages need OCR first, and tables or multi-column layouts can come out in an odd order. Word and other Office files are not read; export them to PDF.
- One user per server: there are API keys and rate limits, but no accounts.
- Not tuned for millions of documents; `docs/scaling.md` describes what would change.

## Replay demo

`pnpm --dir web build:replay` builds a static site that runs from recorded traces and projections in `web/public/replay` (written by `uv run lumen-lab export-replay`). No backend is needed.

## Results

All numbers live in `benchmarks/results/` and in the Lab. Read the data-source label on each one.

| What | Where | Data |
| --- | --- | --- |
| Retrieval leaderboards: recall@2k 0.893 on the Rust Book and Reference, 0.803 on the rmcp code base | `rust-synth-a3-context.md`, `rmcp-synth-a3-context.md`; all configurations in `rust-synth-stage1.md`, `rmcp-synth-stage1.md` | 300 LLM-written questions per corpus, automated pre-review only; see `docs/devlog/M2.md` |
| Calibrated abstention, one rule per collection: 4.3% risk at 27.9% coverage (Rust), 4.0% at 14.6% (rmcp) | `*-a3-context-calibration.json` | synthetic questions, retrieval labels; answers not judged by an LLM |
| Verifier bake-off | `verifier-bakeoff-construction.md` | 100 claims labelled by construction, not by people |
| Latency per stage on a Ryzen 7 5700U | `benchmarks/latency/m1.json`, `docs/devlog/M1.md` | measured |
| Load test, 100 concurrent users: retrieve p95 91 ms at 1,148 req/s; full answers 7/s | `docs/devlog/M6.md` | measured on a GitHub runner, mock LLM |

Human-reviewed test sets, real questions, human claim labels and judged answers are still to come; `docs/RUNBOOK.md` lists the exact commands.

## Compared with other tools

Checked against well-known open-source RAG projects as of mid-2026 (RAGFlow, R2R, Kotaemon, Onyx, Verba) and evaluation libraries (Ragas, DeepEval). Those systems offer citations at the chunk level and evaluate with LLM judges over chunks or answers. Lumen's combination is narrower and different:

- evidence at the level of a sentence span, shared by evaluation, citations and the UI, and re-anchored when documents change;
- a live, local verifier per sentence that never blocks the token stream;
- an abstention threshold chosen by conformal risk control rather than a fixed score;
- a retrieval-debugging view in embedding space that replays real traces;
- one binary that runs on a 6 GB laptop.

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
