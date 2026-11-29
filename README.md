<div align="center">

<img src="web/public/lumen.svg" width="72" alt="" />

# Lumen

**Ask your documents and code. Every sentence is cited, checked against its source, and Lumen says "not found" instead of guessing.**

One Rust binary · SQLite · small CPU models · any OpenAI-compatible LLM · runs on a 6 GB laptop, offline after first start

[![CI](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml/badge.svg)](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/licence-Apache--2.0-black)](LICENSE)
[![Guide](https://img.shields.io/badge/docs-user%20guide-black)](https://erdilatifi.github.io/lumen/)
[![Demo](https://img.shields.io/badge/demo-live%20replay-black)](https://erdilatifi.github.io/lumen/demo/)

[Live demo](https://erdilatifi.github.io/lumen/demo/) · [User guide](https://erdilatifi.github.io/lumen/) · [Quickstart](#quickstart) · [How it works](#how-it-works) · [Proof](#proof)

<img src="docs/images/ask.png" alt="An answer in the Lumen web app: each sentence carries citations and a verdict, sources on the right" width="100%" />

</div>

## Why Lumen

Most RAG tools return fluent text with a list of links. You still have to read the sources to know which sentence is true. Lumen does that reading for you and shows its work:

| | What Lumen does | How you can check it |
| --- | --- | --- |
| **Cited sentences** | Each answer sentence is tied to the exact character span it came from. Click a citation and the passage opens with the span highlighted. | Citations are spans, not chunk ids, so they survive re-chunking and point at the revision the answer saw. |
| **Checked sentences** | While the answer streams, a local NLI model checks every sentence against its cited passage: `supported`, `partial`, `unsupported` or `contradicted`. Only supported sentences reach the verified answer. | κ 0.51 over three classes and 0.81 supported vs not against 100 claims labelled by the owner; a guard catches some one-word swaps and flipped negations (7 of 15 and 15 of 20, model-judged; [Limits](#limits)). A pre-registered bake-off on RAGTruth found no backend that beats the default `nli-deberta-v3-xsmall` (sentence AUROC 0.720 [0.679, 0.768], human-labelled). |
| **Honest refusals** | Lumen answers "not found" when retrieval is weak, when the question names something the documents never mention, or when the answer is not supported. | Each refusal carries its reason; the threshold comes from conformal risk control on synthetic-retrieval-labelled questions. |
| **Measured pipeline** | Gold evidence is stored as character spans, so one ground truth scores any chunker, embedder, reranker, or a system Lumen did not build. | `lumen-lab score-external` gives recall, precision, MRR and nDCG with 95% intervals and the questions whose evidence was lost or gained. |
| **Full trace** | Every query stores what was retrieved, packed, generated and checked, with timings. The Observatory replays it on a 3D map of the index. | `/v1/traces/{id}` and a W3C PROV-O record per trace. |
| **Private by default** | Collections are `local_only`: nothing leaves the machine until you allow a hosted model for that collection. For sensitive data, `no_llm` (or `LUMEN_NO_LLM=1`) lets no LLM read the text at all and answers by quoting sources. | Policy is enforced per collection in the LLM client, before any connection; tests check a recording LLM gets zero requests over HTTP, MCP and the CLI. API keys carry read groups. |

## Quickstart

Requirements: Rust 1.92+, Node 20+ with pnpm (for the web app). About 1 GB of free RAM.

```bash
git clone https://github.com/erdilatifi/lumen && cd lumen
cargo build --release -p lumen-cli
pnpm --dir web install && pnpm --dir web build
```

Index a folder and ask it a question:

```bash
./target/release/lumen ingest ~/notes --collection docs
./target/release/lumen ask "what did I decide about the shed roof?" --collection docs
```

Open the web app at <http://127.0.0.1:7700>:

```bash
./target/release/lumen serve
```

`ingest` takes Markdown, text, PDF, `.docx`, HTML, source code, a git URL or a web page. `ask` prints the answer with numbered citations and a verdict per sentence. `lumen --help` and `lumen <command> --help` describe every option.

On first use Lumen downloads its models into `~/.cache/lumen/models`: the embedder (34 MB) and the verifier (92 MB). After that it works offline. Data lives in `./.lumen` (`--data-dir` changes it).

### Add an LLM

Without an LLM, answers are extractive: Lumen copies the best sentences from the sources, cites and checks them, and says so under the answer. To write real answers:

- **Hosted model.** Copy `.env.example` to `.env`, add a Groq, Gemini or OpenRouter key, then allow hosted models for the collection: `lumen ingest <path> --collection docs --policy remote_allowed` (also works on an existing collection) or **Settings** → Data policy in the web app.
- **Local model.** Run [Ollama](https://ollama.com) with `ollama pull llama3.2:3b`; Lumen finds it at `localhost:11434`, and since nothing leaves the machine it works on `local_only` collections.
- **No LLM at all.** For sensitive documents, `--policy no_llm` on a collection or `LUMEN_NO_LLM=1` for the whole server keeps every LLM, local or hosted, away from the text; answers stay extractive. What this does and does not guarantee is in the [security model](docs/book/src/security.md#no-llm-mode).
- **Offline stand-in.** `lumen mock-llm` streams the copied sentences through the LLM path, to see streaming, verdicts and traces end to end without a key.

Lumen tries the providers in `configs/providers.yaml` in order (mock, Ollama, Groq, Gemini, OpenRouter, Anthropic), skips those the policy forbids or that have no key, and fails over when one does not answer. Each answer names the model that wrote it. Besides OpenAI-compatible servers, native Anthropic, Gemini, Ollama and Azure OpenAI adapters are chosen with `kind` ([configuration](docs/book/src/configuration.md#provider-kinds)).

### Use it from anywhere

```bash
# Coding agents over MCP (Claude Code, Cursor, any MCP client)
claude mcp add --transport http lumen http://127.0.0.1:7700/mcp

# Any OpenAI client: the model names the collection
curl http://127.0.0.1:7700/v1/chat/completions -H 'content-type: application/json' \
  -d '{"model": "lumen/docs", "messages": [{"role": "user", "content": "how are backups verified?"}]}'

# Docker (.env lines must be KEY=value, no trailing ;)
docker compose -f deploy/docker-compose.yml up --build
```

Over MCP an agent can list collections, index a folder, repository or web pages (`index_source`), search with exact spans and no LLM (`search_knowledge`), or ask for a cited, checked answer (`ask_knowledge`). See [HTTP API, OpenAI and MCP](docs/book/src/api.md).

## How it works

```mermaid
flowchart LR
    Q([Question]) --> G{Unmentioned<br/>term?}
    G -- yes --> A1([Not found:<br/>unmentioned_term])
    G -- no --> R[Hybrid retrieval<br/>dense bge-small + BM25<br/>fused by RRF]
    R --> RR[Optional<br/>cross-encoder rerank]
    RR --> P[Pack sources<br/>to a token budget]
    P --> C{Calibrated<br/>confidence?}
    C -- too weak --> A2([Not found:<br/>weak_retrieval])
    C -- ok --> L[LLM writes the answer<br/>citing S1, S2 ...]
    L -- tokens stream --> U([Reader])
    L -- each sentence --> V[NLI verifier<br/>+ swap and negation guard]
    V -- verdicts stream --> U
    V --> F[Verified answer:<br/>supported sentences only]
    F --> T[(Trace: spans, scores,<br/>verdicts, timings)]
```

1. **Ingest.** Files are normalised to text, split into 256-token chunks with a context header, embedded with `bge-small-en-v1.5` (ONNX, on the CPU) and indexed for dense and keyword search. Hidden text, zero-width characters and instruction-like sentences are screened here, to keep a poisoned document from steering the answer; this screening is not measured.
2. **Retrieve.** Dense and BM25 results are fused with reciprocal rank fusion, optionally reranked, and packed to a token budget in rank order.
3. **Decide.** Before calling the LLM, Lumen refuses questions about terms the collection never mentions and questions whose retrieval confidence falls below a threshold fitted by conformal risk control.
4. **Generate.** The LLM gets numbered sources and must cite them. Tokens stream to the reader immediately.
5. **Verify.** Off the token path, each sentence is checked against the passages it cites. Verdicts stream alongside the tokens; the verified answer keeps only supported sentences.
6. **Trace.** Everything is stored and can be replayed, scored, or promoted into an eval case.

<img src="docs/images/trace.png" alt="The trace of one answer: confidence, evidence coverage, and how dense and BM25 ranks fuse into the packed context" width="100%" />

## Architecture

```mermaid
flowchart TB
    subgraph clients[Clients]
        WEB[Web app<br/>React + three.js]
        CLI[lumen CLI]
        MCP[MCP clients]
        OAI[OpenAI clients]
        LAB[lumen-lab<br/>Python]
    end
    subgraph bin[lumen binary]
        SRV[lumen-server<br/>axum: REST, SSE, MCP, OpenAI routes,<br/>auth, rate limit, admission control]
        ING[lumen-ingest<br/>PDF, docx, HTML, code, git, web]
        MOD[lumen-models<br/>ONNX: embedder, reranker, NLI]
        LLM[lumen-llm<br/>providers, failover,<br/>circuit breaker, cache]
        STO[lumen-store<br/>SQLite, vectors, BM25,<br/>revisions, traces]
        CORE[lumen-core<br/>spans, text, budgets, temporal]
    end
    PROV[(Ollama / Groq /<br/>Gemini / OpenRouter)]
    QD[(Qdrant, optional)]
    WEB & CLI & MCP & OAI & LAB --> SRV
    CLI --> ING
    SRV --> ING & MOD & LLM & STO
    ING & MOD & LLM & STO --> CORE
    LLM --> PROV
    STO -.-> QD
```

| Crate | Responsibility |
| --- | --- |
| `lumen-core` | Spans in Unicode code points (the same in Rust, Python and the browser), text normalisation, budget tokens, time parsing |
| `lumen-store` | SQLite schema and migrations, brute-force and Qdrant vector backends, BM25, document revisions, traces, keys |
| `lumen-ingest` | Loaders for files, git repositories and web pages; chunkers; hidden-text and injection screening; code-symbol graph |
| `lumen-models` | ONNX Runtime models on the CPU (or DirectML), downloaded and checksummed on first use; hardware profiles |
| `lumen-llm` | OpenAI-compatible streaming client, provider order and failover, per-collection policy, circuit breaker, generation cache |
| `lumen-server` | Retrieval, answering, verification and abstention; HTTP API with RFC 7807 errors; MCP; OpenAI routes; web app hosting |
| `lumen-stats` | Clopper-Pearson bounds, reviewer miss bounds from hidden controls, fixed-sequence Learn-then-Test, grounding certificates, confidence sequences and drift alarms; pure Rust |
| `lumen-cli` | The `lumen` binary: `serve`, `ingest`, `query`, `ask`, `mcp`, `mock-llm`, keys, collections, indexes, lab tools |

The Python package `lumen-lab` (in `python/`) builds test sets, runs staged experiments with paired bootstrap tests, scores external systems, fits calibration and runs the CI quality gate. Design decisions are recorded in [`docs/adr/`](docs/adr/) and each milestone in [`docs/devlog/`](docs/devlog/).

<div align="center">
<img src="docs/images/observatory.png" alt="The Observatory: a 3D map of the index with a query's evidence highlighted" width="100%" />
<sub>The Observatory: every chunk of the index placed by its embedding, with one question's retrieved and cited evidence lit up.</sub>
</div>

## Proof

Every number below links to the file it comes from and carries its label type, as defined in [`docs/claims-ledger.md`](docs/claims-ledger.md), which also lists each one's known problems:

- **human-labelled**: written or checked by a person, with no model deciding the label.
- **model-judged**: decided by an LLM, an NLI model or the AI coding assistant that ran the milestone.
- **synthetic-retrieval-labelled**: gold spans written with the question by an LLM, from one passage.
- **constructed**: the label follows from how the item was built (a known edit, a known swap, an injected payload).
- **measured**: a timing or a size; no label is involved.

| What | Result | Label type | Data |
| --- | --- | --- | --- |
| Retrieval, Rust Book and Reference | recall@2k **0.893** [0.859, 0.925] ([results](benchmarks/results/rust-synth-a3-context.md)) | synthetic-retrieval-labelled | 300 LLM-written questions, gold spans |
| Retrieval, rmcp code base | recall@2k **0.803** [0.758, 0.846] ([results](benchmarks/results/rmcp-synth-a3-context.md)) | synthetic-retrieval-labelled | 300 LLM-written questions, gold spans |
| Retrieval, 60 real questions written by a person | recall@2k **0.848** with the adapted embedder (+0.094 over the stock one, p 0.033) ([results](benchmarks/results/rust-real-stage1.md)) | human-labelled questions; who picked the gold spans is not recorded | `rust-real-60` |
| Verifier against people | κ **0.51** [0.39, 0.62] over three classes, **0.81** [0.68, 0.92] supported vs not ([results](benchmarks/results/m22-verifier-human-raw.md)) | human-labelled, one labeller | 100 claims labelled by the owner, raw labels. After the AI assistant changed 24 labels while it could see the construction labels: 0.79 / 0.85, model-judged, not a blind human measure ([results](benchmarks/results/m22-verifier-human-adjudicated.md)) |
| Answers on held-out questions, hosted models | **2.4%** / **5.0%** wrong at **73%** / **79%** coverage after a model-made audit (strict: 18.4% / 15.1%); v1 answered 45% / 44% ([results](benchmarks/results/m23-heldout-answers.md)) | model-judged | Rust docs / rmcp test split; an LLM judge, corrected by an AI assistant's review of its "incorrect" verdicts and of mislabelled questions; not human-verified |
| Prompt injection | payload reaching the answer **64–89% → 0%** with scrubbing, no change in clean accuracy ([rust](benchmarks/results/m14-attack.md), [rmcp](benchmarks/results/m14-attack-rmcp.md)) | constructed | 267 dev questions, attack suite, mock LLM: whether a real model obeys a payload is not measured |
| Temporal questions | recall@1 **62.3% vs 24.6%** on questions naming a release ([results](benchmarks/results/m21-temporal.md)) | constructed | 61 dated rmcp releases |
| Span re-anchoring on real revisions | **0** false anchors in 2,457 spans whose text survives verbatim, 0.0% [0.0, 0.2]; reworded and deleted evidence awaits human labels ([results](benchmarks/results/m24-real-edit-reanchoring.md)) | constructed | 11 revision pairs of the Rust docs, rmcp and release notes; measured after a fix found on this data (2 before) |
| Citation rot audit (`lumen-lab audit-citations`) | verdict agrees with the constructed one on **2,511 / 2,511** citations, 100% [99.8, 100]; rewritten and repeated text awaits human labels ([results](benchmarks/results/m25-citation-audit.md)) | constructed | the same 11 revision pairs as W3C annotations; no model at any step |
| Load, 100 concurrent users | retrieve p95 **91 ms** at 1,148 req/s ([devlog](docs/devlog/M6.md)) | measured | GitHub runner, mock LLM |
| Scale | 1M chunks, search p95 **163 ms**, 428 MB server memory ([devlog](docs/devlog/M6.md), [notes](docs/scaling.md)) | measured | one 5.8 GB laptop, hashing embedder |

### What we know

- Retrieval scores on LLM-written questions are high on prose (0.893) and lower on code (0.803); on 60 questions written by a person the adapted embedder reaches 0.848.
- Spans whose text survives an edit verbatim are re-anchored without a false anchor on real revisions, and the citation audit agrees with every constructed verdict on those strata.
- Scrubbing at ingest stops injected payload text from reaching the answer with the mock LLM.
- Temporal scoping helps questions that name a release.

### What we do not know

- How well answers hold up when people judge them. The answer figures are model-judged; the blind human audit is pre-registered and waits for the owner to name two reviewers.
- How reliable the human verifier labels are: there is one labeller and no second person.
- How re-anchoring and the citation audit do on reworded, repeated or deleted evidence (789 spans): those strata wait for human labels.
- Whether a real model obeys an injected payload; only the mock LLM was measured.
- How retrieval does on questions people write in general: 300 of each set are LLM-written from one passage, and only 60 are a person's. A human check of whether those gold spans contain the answer, and whether another passage also answers, is pre-registered and waits for human labels.

Run the same measurements yourself with `lumen-lab` (see [Scoring retrieval](docs/book/src/evaluation.md)).

## Score your own retrieval in five minutes

No server, model or API key is needed. You need Python 3.13 and [uv](https://docs.astral.sh/uv/).

```bash
cd python
uv sync
uv run lumen-lab score-external ../examples/score-external/results-paragraphs.jsonl \
  --bundle ../examples/score-external/eval-set.json --budget 60 \
  --baseline ../examples/score-external/results-fixed-120.jsonl
```

The report shows recall, context precision, MRR and nDCG@10 with 95% intervals, a paired comparison with the baseline, and the questions whose evidence was lost or gained. [`examples/score-external/README.md`](examples/score-external/README.md) describes the format, which any retrieval system can produce.

## Audit citations for rot

Citations kept outside Lumen, in notes, reports or annotation tools, drift when their sources change. `lumen-lab audit-citations` reads W3C Web Annotations, one JSON object per line with a `TextQuoteSelector` and a `TextPositionSelector` on a file path, and gives each citation one verdict: `intact`, `moved` (new offsets, and a flag when the quote is repeated), `changed` (a proposed relocation that needs review), `lost` or `missing` (the file is gone). It needs no server, model or network, and exits 1 when any citation is not intact, so it can run in CI.

```bash
pip install ./python
lumen-lab audit-citations citations.jsonl --root path/to/sources --json audit.json --md audit.md
```

Offsets are code points into the text after CRLF becomes LF and invisible characters are removed, as Lumen ingests it. What each verdict guarantees, and what it does not, is in [`docs/citation-audit.md`](docs/citation-audit.md).

## Check an answer you already have

`lumen verify` checks answers from any RAG system against the passages they were written from, sentence by sentence, with a local NLI model and no network. Ragas and DeepEval rows are read as they are.

```bash
lumen verify answers.jsonl --out reports.jsonl --fail-on "contradicted>0"
```

Each sentence is `supported`, `partial`, `unsupported`, `contradicted` or `uncertain`, with reasons and evidence offsets into the passages as sent. The exit code makes it a CI check; `POST /v1/verify` serves the same report. The format is [`docs/verify-format.md`](docs/verify-format.md). With the default model it checks about 2 sentences per second on long passages (measured; [baseline](benchmarks/results/verify-baseline.md)).

`--assurance exact` (or `options.assurance: "exact"`) needs no model: a sentence is released only when its words appear verbatim in a passage and no context rule fires, and a pure-Python re-checker (`lumen-lab exact-recheck`) re-derives every report. It misses its pre-registered target: on a constructed set, 13 of 70 released quotes were context errors (18.6%; one-sided 95% upper bound 27.9%; constructed, written by a model; [results](benchmarks/results/exact-context.md)). On RAGTruth QA fit it releases 1.8% of sentences (measured; [coverage](benchmarks/results/exact-coverage.md)).

## Features

<details>
<summary>Everything that ships, and what is still experimental</summary>

| Capability | Status |
| --- | --- |
| Ingest PDFs, Word `.docx`, Markdown, HTML, text, source code, git repositories and web pages; hybrid dense and keyword retrieval | shipped |
| Answers with sentence-level citations, an extractive fallback without an LLM | shipped |
| Per-sentence verification by a local NLI model while the answer streams; contradicted sentences marked | shipped |
| Verified-only answers (`verify.strict`) and abstaining on terms the collection never mentions | shipped |
| Span-anchored retrieval metrics: recall at a token budget, context precision, MRR, nDCG@10, bootstrap intervals | shipped |
| Re-anchoring gold spans after documents change; source revisions with `lumen gc` | shipped |
| Web app with the Observatory (3D map of the index, query replay) | shipped |
| MCP server (`lumen mcp`, `/mcp`) and `/v1/chat/completions` | shipped |
| Provider failover across mock, Ollama, Groq, Gemini and OpenRouter, per-collection data policy | shipped |
| Validity intervals, supersession and `--as-of` replay of the corpus as it stood on a date | shipped |
| Injection and hidden-text defences at ingest | shipped |
| Access groups on API keys and collections | shipped |
| Admission control and hardware profiles (`lite` to `server`) | shipped |
| Provenance as W3C PROV-O per trace; span remapping through edits; drift by kind | shipped |
| Checking another system's answers against its passages (`lumen verify`, `POST /v1/verify`) | experimental: the `uncertain` margin is an exploratory fit on 100 single-labeller claims |
| Exact assurance (`--assurance exact`): verbatim quotes with context rules, no model | experimental: missed its T10 target on the constructed set |
| Scoring another system's retrieval results (`lumen-lab score-external`) | experimental: the input format may change |
| Citation rot audit for W3C Web Annotations (`lumen-lab audit-citations`) | experimental: `changed` is a proposal whose precision is not yet measured |
| Calibrated abstention with conformal risk control; the Risk Contract | experimental: holds a 5% risk only by answering a minority of questions |
| Scanned PDFs through an OCR command named in `LUMEN_OCR_COMMAND` | experimental: no OCR tool ships with Lumen |
| Code-symbol graph for source code | experimental: opt-in |
| Prebuilt archives for Linux x86-64, macOS arm64 and Windows x86-64 | there is no release yet; the release workflow builds them on a version tag |

</details>

## Limits

- **Abstention costs coverage.** At a 5% risk target the calibrated rule answers 27.9% of questions on the Rust docs and 14.6% on rmcp; at about 70% coverage the risk is 15–18.5% (synthetic-retrieval-labelled: the labels come from retrieval scores, not people; [rust](benchmarks/results/rust-synth-a3-context-calibration.json), [rmcp](benchmarks/results/rmcp-synth-a3-context-calibration.json)).
- **The verifier misses some swaps.** It catches 7 of 15 one-word swaps and reads 15 of 20 negations correctly (model-judged: owner labels adjudicated by the AI assistant; [results](benchmarks/results/m22-verifier-human-adjudicated.md)). Checking a sentence takes 94 ms p50 and 1.7 s p95 on an idle laptop, off the token path (measured; [results](benchmarks/results/verifier-latency-idle.md)).
- **Standalone checking is slow with a model.** `lumen verify` with the default NLI model checks 2.0 sentences per second on five-claim answers over long passages, 3.5 s p95 per answer, under 500 MB of memory (measured, one run; [baseline](benchmarks/results/verify-baseline.md)).
- **Exact assurance releases context errors.** On a constructed set 13 of 70 released quotes were context errors (18.6%; one-sided 95% upper bound 27.9%), against a 1% target, and it releases 1.8% of RAGTruth QA fit sentences (constructed; measured; [results](benchmarks/results/exact-context.md)).
- **Answer quality is judged by models.** The 87% / 84% correct figures compare answers with model-written references using model judges (model-judged; [devlog](docs/devlog/M16.md)).
- **Most benchmark questions are synthetic.** On 60 learner-style questions recall@2k falls from 0.86 to 0.78 (synthetic-retrieval-labelled; [results](benchmarks/results/rust-learner-stage1.md)); 60 questions written by a person give 0.85 with the adapted embedder (human-labelled questions; [results](benchmarks/results/rust-real-stage1.md)).
- **Documents.** PDFs are read for their text layer; tables and multi-column layouts can come out in an odd order. Word is read as `.docx` only.
- **Access.** Access is by API key and read groups per collection; there are no user accounts.
- **Scale.** Tested to one million chunks on one laptop; beyond a few million, use Qdrant (`LUMEN_VECTOR_BACKEND=qdrant`).

The full list with sources is in [Limits](docs/book/src/limits.md).

## Related tools

Evaluation tools such as Ragas, DeepEval, Phoenix, Langfuse and promptfoo score RAG pipelines, often with LLM judges. RAG applications such as RAGFlow and Onyx answer with citations. Lumen does not claim citations or checks as new. What it adds is one ground truth, gold evidence as character spans, that survives a change of chunker, is re-anchored when documents change, and is used both to score retrieval and to cite and check answers, in one binary that runs on a laptop.

## Status

As of 2026-11-23. Each milestone has a devlog in [`docs/devlog/`](docs/devlog/); every number's status is in the [claims ledger](docs/claims-ledger.md).

### Done

- **Engine (M0–M1, M15, M20).** Ingest of Markdown, code, PDF, `.docx` and web pages; chunking (fixed, recursive, semantic, code-aware, with optional context headers); hybrid search with reranking; SQLite and Qdrant backends; hardware profiles from a 6 GB laptop up.
- **Answers and trust (M3–M4, M7, M10, M13–M14, M17).** Sentence-level citations as character spans, a verifier that checks each sentence against its evidence, calibrated abstention, partial answers, the Risk Contract in the API, prompt-injection scrubbing, provenance and temporal scoping.
- **Evaluation (M2, M8–M9, M11, M21, M23).** `lumen-lab` with span gold, frozen held-out splits, bootstrap intervals, the quality gate and external scoring with a frozen results format.
- **Documents that change (M14, M24–M25).** Span re-anchoring across revisions and the citation rot audit, measured on real revisions.
- **Interfaces (M3, M5–M6, M22, M26–M27).** HTTP API with RFC 7807 errors, MCP server, OpenAI-compatible endpoint, CLI, React app with the Observatory, Docker deploy, no-LLM mode, native Anthropic, Gemini, Ollama and Azure adapters.
- **Release hygiene (M28).** Label type and source on every README number, property tests on untrusted input, timing races removed from tests, contribution guide.
- **Chunk-ID vs span gold (M29).** Pre-registered on 6 corpora (Rust Book, Rust Reference, rmcp, SQuAD dev, QASPER dev, CUAD test) and 6 chunker or embedder configurations. Chunk gold matched by overlap changed a significant ordering only on rmcp (2 of 15 pairs); the other five corpora are inconclusive. Strict chunk-ID hit@5 cannot score a chunker other than the reference one; RAGlign's coverage hit@5 ranks configurations like Lumen's span recall. [Results](benchmarks/results/chunk-gold.md), [comparison with prior work](docs/research/chunk-eval-prior-art.md).
- **Standalone verifier (M31).** The checker moved into the `lumen-verify` crate, with no network dependency, and is served as `lumen verify` and `POST /v1/verify` in the `lumen-verify/0.1` format. Batched NLI scoring, an `uncertain` verdict inside a margin fitted on dev claims, reason codes, and a measured throughput baseline. [Devlog](docs/devlog/M31.md).
- **Exact assurance (M33).** `--assurance exact` on `lumen verify` and `POST /v1/verify`: normalised verbatim matching with offsets and context rules, with Rust and Python agreeing on every measured item. Its pre-registered T10 measurement missed the target. [Devlog](docs/devlog/M33.md).

### In progress

- **Answer quality.** Risk-coverage curves and error gates on held-out answers, implemented in `lumen-lab`; a blind claim audit sheet for human labels.
- **Verification and polish pass.** Lint, tests and a walk through every page of the web app at desktop and phone widths.

### Waiting on the owner

These cannot be finished without a person or an account:

- **Human labels.** The blind sheets are generated and the labelling page is in `lumen-lab`. They cover the gold-span validation (answer containment and ambiguity), the held-out answer audit, the reworded and deleted strata of re-anchoring and the citation audit (789 spans), and a second labeller for the verifier κ.
- **Names.** Whether `lumen-verify` is free on crates.io and PyPI before anything is published.
- **A second labeller for the margin set**, so the `uncertain` margin can be fitted on agreed labels.
- **Hosted model keys** for the answer-quality runs that need a real LLM, including whether a real model obeys an injected payload.
- **Dependency audit tools.** `cargo install cargo-deny cargo-audit`, then `cargo deny check` and `cargo audit`.
- **Demo video**, recorded once the items above are settled.

## Repository

| Path | What |
| --- | --- |
| [`crates/`](crates/) | the Rust workspace (see [Architecture](#architecture)) |
| [`python/`](python/) | `lumen-lab`: test sets, experiments, external scoring, quality gate, calibration |
| [`web/`](web/) | React app with the Observatory; `pnpm --dir web build:replay` builds the static demo |
| [`configs/`](configs/) | pipelines, prompts, providers |
| [`benchmarks/`](benchmarks/) | pinned corpora, gate baseline, results, load test |
| [`docs/`](docs/) | user guide (`docs/book/`), ADRs, devlog per milestone, [`RUNBOOK.md`](docs/RUNBOOK.md) |
| [`deploy/`](deploy/) | Dockerfile and compose with optional Qdrant and Prometheus |

[`CONTRIBUTING.md`](CONTRIBUTING.md) has the build, test and lint commands. Report security issues as described in [`SECURITY.md`](SECURITY.md).

## Licence

Apache-2.0 ([`LICENSE`](LICENSE)).

The recorded demo in `web/public/replay` and the benchmark claims in `benchmarks/labels` contain text from [The Rust Programming Language](https://github.com/rust-lang/book) and [The Rust Reference](https://github.com/rust-lang/reference), both © the Rust Project Developers and licensed under MIT or Apache-2.0. Corpus B, [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk), is fetched at a pinned commit and not redistributed.

The chunk-gold study (`lumen-lab public-sets`) downloads three public datasets from their official sources, checks a pinned SHA-256 and keeps them in the gitignored `data/corpora/`; none is redistributed here. [SQuAD v1.1](https://rajpurkar.github.io/SQuAD-explorer/) (Rajpurkar, Zhang, Lopyrev and Liang, EMNLP 2016) is licensed CC BY-SA 4.0; text and answer spans derived from it keep that licence and that attribution. [QASPER](https://allenai.org/data/qasper) (Dasigi et al., NAACL 2021) and [CUAD](https://github.com/TheAtticusProject/cuad) (Hendrycks, Burns, Chen and Ball, NeurIPS Datasets and Benchmarks 2021) are licensed CC BY 4.0.
