# Lumen

Change the chunker, keep the gold spans, and see which evidence was lost or gained.

Lumen stores gold evidence as character spans in the source documents, not as chunk ids. Any retrieval pipeline can therefore be scored on the same ground truth: a different chunker, embedder or reranker, or a system Lumen did not build at all. The same spans are used for citations in Lumen's own answers. When a document changes, the spans are re-anchored to the new text.

Lumen is also a self-hosted question-answering engine: one Rust binary with SQLite and small CPU models, plus any OpenAI-compatible LLM. It links each answer sentence to its evidence and abstains when the evidence is weak.

## Status

| Capability | Status |
| --- | --- |
| Span-anchored retrieval metrics: recall at a token budget, rank-aware context precision, MRR, nDCG@10, bootstrap intervals | shipped |
| Scoring another system's retrieval results (`lumen-lab score-external`) | experimental: new; the input format may change |
| Ingest PDFs, Word `.docx`, Markdown, HTML, text, source code, git repositories and web pages; hybrid dense and keyword retrieval | shipped |
| Scanned PDFs through an OCR command you install and name in `LUMEN_OCR_COMMAND` | experimental: tested with a stand-in command, no OCR tool ships with Lumen |
| Answers with sentence-level citations, an extractive fallback without an LLM | shipped |
| Per-sentence verification by a local NLI model while the answer streams | shipped: κ 0.68 on 100 human labels after adjudication; misses one-word swaps (see Limits) |
| Verified-only answers (`verify.strict`) and abstaining when a question names a term the collection never mentions | experimental: neither check abstained on any of 593 answerable eval questions; see the M6 devlog for overall abstain rates and what it does not catch |
| Calibrated abstention with conformal risk control | experimental: holds 5% risk only by answering a minority of questions (see Limits) |
| Re-anchoring gold spans after documents change | shipped; every lab scoring run re-anchors first and reports exact, fuzzy and stale counts |
| Web app with the Observatory (3D map of the index, query replay) | shipped |
| MCP server (`lumen mcp`, `/mcp`) and `/v1/chat/completions` | shipped |
| Prebuilt archives for Linux x86-64, macOS arm64 and Windows x86-64 | experimental: the release workflow builds them; no release is published yet |
| Source revisions: old text kept per content change, spans and citations name their revision, outdated indexes flagged, `lumen gc` | shipped (ADR 0014) |
| Judged answer quality with hosted models | measured: 87% (Rust Book and Reference) and 84% (rmcp) of shown answers judged correct, 2.8% and 5.4% judged incorrect; references and verdicts are model-made (M16, M17) |
| Risk Contract: a stated wrong-answer bound per collection, carried in the API and shown in the Lab | experimental: no collection is certified at a 10% target; the best bounds are 65.9% (rust) and 52.0% (rmcp) |
| Provenance: a W3C PROV-O record for every trace at `/v1/traces/{id}/provenance` | shipped |
| Validity and time: documents carry a validity interval and can supersede each other; `--as-of` replays the corpus and earlier revision text as it stood on a date; claims on expired documents are marked `stale` | shipped (M14, M19) |
| Injection and hidden-text defences: zero-width and bidi characters, CSS-hidden HTML, hidden PDF text and image alt text are handled at ingest; instruction-like sentences are flagged and can be scrubbed | shipped: on 267 dev questions scrubbing takes injection success from 64–89% to 0% with no change in clean accuracy |
| Span remapping through edits (`/v1/remap`) and drift by kind (query, corpus, retrieval, quality) | shipped |
| Code-symbol graph for source code | experimental: opt-in; no significant gain measured with the mock generator |
| Admission control: one CPU budget, requests over `LUMEN_LATENCY_BUDGET_MS` get 503 with `Retry-After` | shipped |
| Hardware profiles: `lite`, `standard`, `workstation`, `server`, picked at startup or forced with `--profile`; shown at `GET /v1/system`, in Settings and in the serve banner | shipped; only thread and batch settings change, never a quality setting, and only `lite` is measured (M20) |
| Index management: `lumen index list`, `lumen index rm <id>` | shipped |
| Access groups: API keys belong to groups, each collection lists the groups that may read it; the collection list, search, ask, the OpenAI-compatible routes and MCP all filter by them, and a hidden collection answers 404 like a missing one | shipped (M21); groups work per collection, not per document; no user accounts or sign-in |

## Score your own retrieval in five minutes

You need Python 3.13 and [uv](https://docs.astral.sh/uv/). No server, model or API key is needed for this part.

```
cd python
uv sync
uv run lumen-lab score-external ../examples/score-external/results-paragraphs.jsonl \
  --bundle ../examples/score-external/eval-set.json --budget 60 \
  --baseline ../examples/score-external/results-fixed-120.jsonl
```

The report shows recall, context precision, MRR and nDCG@10 with 95% intervals, a paired comparison with the baseline, and the questions whose evidence was lost or gained. `examples/score-external/README.md` describes the results format: one JSON line per question with ranked passages, given as text or as document offsets. It also covers how to build an eval set on your own documents and export it with `lumen-lab export-eval-set`.

## Run Lumen on your documents

### From a release archive

Download the archive for your platform from the repository's Releases page, unpack it and run:

```
./lumen serve
```

Open http://127.0.0.1:7700. The archive holds the binary, the web app, `configs/` and `.env.example`. Nothing else is needed: no Rust, Node or Python. On Windows, keep `DirectML.dll` next to `lumen.exe`. The [Microsoft Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist) must be installed.

### From source

Requirements: Rust 1.88+, and Node 20+ with pnpm for the web app.

```
cargo build --release -p lumen-cli
pnpm --dir web install && pnpm --dir web build
./target/release/lumen serve
```

### First run

- Models download on first use into `~/.cache/lumen/models` (`LUMEN_MODELS_DIR` overrides it): the embedder (34 MB) and the NLI verifier (92 MB). The optional reranker adds 23 MB. After that Lumen works offline.
- Plan for about 1 GB of free RAM while ingesting and answering. A 6 GB laptop is enough. Lumen picks a hardware profile from the RAM and cores it finds and prints it in the `lumen serve` banner; `--profile lite|standard|workstation|server` or `LUMEN_PROFILE` overrides it (see `docs/RUNBOOK.md`).
- Data lives in `./.lumen` (`--data-dir` or `LUMEN_DATA_DIR` changes it). `lumen serve` prints the data, config and model directories it uses.

Then:

1. **Corpus** → create a collection → **Ingest** → drop files or a folder onto the page, or give a server path, a git URL or web pages.
2. **Ask** a question. Click a citation to open the source passage; open **Trace** to see how the answer was found.

From the terminal: `lumen ingest <path> --collection docs`, `lumen query "..." --collection docs` for retrieval only, `lumen ask "..." --collection docs` for an answer.

From a coding agent, over MCP while `lumen serve` runs:

```
claude mcp add --transport http lumen http://127.0.0.1:7700/mcp
```

The agent can then list collections, index a folder, git repository or web pages with `index_source`, and call `search_knowledge` (passages with exact spans, no LLM) or `ask_knowledge` (cited answers). See [HTTP API, OpenAI and MCP](docs/book/src/api.md).

Answers use the extractive fallback until you add an LLM. Copy `.env.example` to `.env` and add a Groq, Gemini or OpenRouter key, or run `lumen mock-llm --port 7701` as an offline stand-in. Collections are `local_only` by default, so nothing leaves the machine. To let a collection use a hosted model, set it to `remote_allowed` in Settings.

Docker: `docker compose -f deploy/docker-compose.yml up --build` builds the image locally (`--profile stack` adds Qdrant, `--profile observability` adds Prometheus). No image is published.

## Limits

- **Abstention costs coverage.** With a 5% risk target, the calibrated rule answers 27.9% of questions on the Rust Book and Reference (risk 4.3%) and 14.6% on the rmcp code base (risk 4.0%). At about 70% coverage the risk is 15.0% and 18.5%. The labels are synthetic questions scored by retrieval (recall ≥ 0.5 counts as good); no answer was judged by a person or an LLM. Sources: `benchmarks/results/*-a3-context-calibration.json`, `docs/devlog/M4.md`.
- **The verifier misses one-word swaps.** On 100 hand-labelled claims (exact, trimmed, joined, negated, swapped, foreign), adjudicated against the written rules, `nli-deberta-v3-xsmall` reaches κ 0.68 [0.56, 0.79] over three classes and 0.74 [0.60, 0.87] for supported vs not; on the raw hand labels it is 0.42 and 0.70, the gap being mostly joined claims the labeller first marked unsupported instead of partial (`docs/devlog/M4.md`). It catches only 1 of 15 swapped claims and reads 6 of 20 negations as partial. The hosted judge (gpt-oss-120b, κ 0.83) misses 9 of the 15 swaps too. A swap guard downgrades a supported claim whose numbers are missing from its premises or whose names and identifiers are missing from the cited chunks. On 106 claims built from number and name swaps it lifts κ for supported vs not from 0.76 to 0.86 and cuts the swaps passed as supported from 9 of 76 to 4, with no false downgrades on 30 exact claims; it still passes a name taken from elsewhere in the cited chunk, and it is not measured on paraphrased answers (`verifier-swap-guard-swaps.md`). It changes nothing on the common-word swaps above (`verifier-swap-guard-construction.md`). Checking a sentence takes 191 ms p50 and 707 ms p95, off the token path. Sources: `benchmarks/results/verifier-bakeoff-human-adjudicated.md`, `judge-claims-human-adjudicated-groq-oss.md`, `verifier-bakeoff-construction.md`, `verifier-bakeoff-llm.md`.
- **Answer correctness is judged by models, not people.** The hosted-model stages compare answers with model-written references and model judges, so the numbers are agreement with them, not truth. On rust dev, 24 of 44 answers are shown and judged correct and none incorrect; the rest are held back, often on answers the judge calls correct (`docs/devlog/M17.md`).
- **The benchmark questions are synthetic.** The 300 questions per corpus were written by an LLM and 10% of them reviewed by another LLM (22% rejected). On 60 learner-style questions that do not reuse the book's wording, recall@2k falls from 0.86 to 0.78. Questions and labels from people are still to come.
- Context precision results in `benchmarks/results/` before 2026-11-14 use an older definition that could not separate configurations; see `docs/devlog/M2.md`.
- PDFs are read for their text layer; scanned PDFs need an OCR tool named in `LUMEN_OCR_COMMAND`, and tables or multi-column layouts can come out in an odd order. Word is read as `.docx`; older `.doc` and other Office files are not.
- No user accounts: access is by API key, rate limit and read groups per collection (`lumen key create --groups`, `lumen collection groups`; `docs/RUNBOOK.md`). Documents with different readers must go in different collections.
- Measured up to one million chunks on one 5.8 GB laptop (p95 search 163 ms, 428 MB server memory, 8.5 GB on disk) with a fast test embedder; with the default embedder on a CPU, ingest is the limit, not search. Beyond a few million chunks, use Qdrant (`LUMEN_VECTOR_BACKEND=qdrant`). Numbers and assumptions in `docs/scaling.md`.

## Results

All numbers live in `benchmarks/results/` and in the Lab. Read the data-source label on each one.

| What | Where | Data |
| --- | --- | --- |
| Retrieval leaderboards: recall@2k 0.893 on the Rust Book and Reference, 0.803 on the rmcp code base | `rust-synth-a3-context.md`, `rmcp-synth-a3-context.md`; all configurations in `rust-synth-stage1.md`, `rmcp-synth-stage1.md` | 300 LLM-written questions per corpus, automated pre-review only |
| Calibrated abstention | `*-a3-context-calibration.json` | synthetic questions, retrieval labels |
| Learner-style questions: recall@2k 0.782 on the Rust Book and Reference | `rust-learner-stage1.md` | 60 LLM-written questions, gold spans fixed before the run |
| Fine-tuned embedder (bge-small, self-supervised pairs, 3 seeds): +4.2 points chunk recall@10 and +11 MRR on held-out documents in the notebook; inside Lumen no gain on held-out documents, +5.4 points hybrid recall@2k on unseen learner-style questions about the documents it adapted to | `docs/devlog/M5.md`, `rust-synth-v2-heldout.md`, `rust-learner-v2-heldout.md` | synthetic and learner-style questions, paired bootstrap |
| Verifier bake-off, hosted judge and swap guard | `verifier-bakeoff-human-adjudicated.md`, `judge-claims-human-adjudicated-groq-oss.md`, `verifier-bakeoff-construction.md`, `verifier-bakeoff-llm.md`, `verifier-swap-guard-swaps.md` | 100 claims labelled by hand (raw and adjudicated), by construction and blind by an LLM; 106 number and name swaps |
| Latency per stage on a Ryzen 7 5700U | `benchmarks/latency/m1.json`, `docs/devlog/M1.md` | measured |
| Load test, 100 concurrent users: retrieve p95 91 ms at 1,148 req/s; full answers 7/s | `docs/devlog/M6.md` | measured on a GitHub runner, mock LLM |
| Judged answers with hosted models: 87% / 84% of shown answers correct, 2.8% / 5.4% incorrect | `docs/devlog/M16.md`, `docs/devlog/M17.md` | model-written references, model judges |
| First token: cold 1805 → 626 ms after the verifier load moved off the token path | `docs/devlog/M18.md` | measured on the 5.8 GB laptop, mock LLM |
| Hardware profiles: forced `standard` against detected `lite` on the same laptop, same quality, not faster | `m20-compare.md`, `docs/devlog/M20.md` | rust dev, open-loop load at 1–8 rps |

## Related tools

Evaluation libraries and platforms such as Ragas, DeepEval, Phoenix, Langfuse, LangSmith, Braintrust, promptfoo, Evalsi and ContextTrace score RAG pipelines, often with LLM judges, and several run as CI release gates. RAG applications such as RAGFlow and Onyx answer with citations. Lumen does not claim citations, per-sentence checks or release gates as new. Its narrower focus is gold evidence as character spans: one ground truth that survives a change of chunker and is re-anchored when documents change, used both to score retrieval and to cite answers.

## Repository

| Path | What |
| --- | --- |
| `crates/` | `lumen-core` (types, text, spans), `lumen-store` (SQLite), `lumen-ingest`, `lumen-models` (ONNX), `lumen-llm`, `lumen-server` (HTTP, SSE, MCP), `lumen-cli` |
| `python/` | `lumen-lab`: test sets, staged experiments, external scoring, quality gate, calibration, verifier bake-off, UMAP, replay export |
| `web/` | React app with the Observatory; `pnpm --dir web build:replay` builds a static demo from recorded traces |
| `examples/` | scoring another system's retrieval |
| `configs/` | pipelines, prompts, providers |
| `benchmarks/` | pinned corpora, gate baseline, results, load test |
| `docs/` | user guide in `docs/book/` (mdBook, published to GitHub Pages), ADRs, devlog per milestone, `RUNBOOK.md` |

`CONTRIBUTING.md` has the build, test and lint commands. Report security issues as described in `SECURITY.md`.

## Licence

Apache-2.0 (`LICENSE`).

The recorded demo in `web/public/replay` and the benchmark claims in `benchmarks/labels` contain text from [The Rust Programming Language](https://github.com/rust-lang/book) and [The Rust Reference](https://github.com/rust-lang/reference), both © the Rust Project Developers and licensed under MIT or Apache-2.0. Corpus B, [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk), is fetched at a pinned commit and not redistributed.
