<div align="center">

<img src="web/public/lumen.svg" width="72" alt="" />

# Lumen

**Checks each sentence of an answer against the passages it cites, and says "not found" instead of guessing.**

One Rust binary · SQLite · small CPU models · any OpenAI-compatible LLM · offline after first start

[![CI](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml/badge.svg)](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/licence-Apache--2.0-black)](LICENSE)
[![Guide](https://img.shields.io/badge/docs-user%20guide-black)](docs/book/src/introduction.md)

[What it is](#what-lumen-is) · [Features](#features) · [Web app](#the-web-app) · [Four ways in](#four-ways-in) · [Assurance presets](#assurance-presets) · [Limits](#limits) · [User guide](docs/book/src/introduction.md) · [Method](docs/method/paper.md) · [Claims ledger](docs/claims-ledger.md)

<img src="docs/images/ask.png" alt="An answer in the Lumen web app: each sentence carries citations and a verdict, sources on the right" width="100%" />

</div>

## What Lumen is

Lumen is a question-answering engine for your own documents that you run yourself. Point it at notes, manuals, papers, contracts or a code base, ask a question, and it writes an answer in which every sentence cites the passage it came from. A small model on your machine then reads each sentence against its sources and marks it supported, partial, unsupported or contradicted. When the documents do not hold the answer, Lumen says "not found" instead of guessing.

It is for people who need to trust an answer before they use it: teams with internal knowledge bases, reviewers who must sign off on generated text, and developers who want to check the output of an LLM they already run. It is also a workbench: every answer keeps a trace, and the lab measures retrieval and checking against labelled questions.

```mermaid
flowchart LR
    D[Your documents] -->|ingest| I[(Index)]
    Q([Question]) --> I
    I -->|best passages| A[Answer with<br/>a citation per sentence]
    A --> V{Each sentence<br/>checked}
    V -->|supported| OK([Shown to the reader])
    V -->|not supported| X([Flagged or dropped])
    I -->|nothing relevant| NF([Not found])
```

## Features

| | |
| --- | --- |
| **Cited answers** | Each sentence carries numbered citations to exact character spans in the sources. |
| **Sentence checking** | A local NLI model gives every sentence a verdict while the answer streams in. |
| **Honest refusals** | Unmentioned terms and weak retrieval end in "not found" rather than a made-up answer. |
| **Hybrid retrieval** | Dense embeddings and BM25 keyword search, fused by reciprocal rank and packed to a token budget. |
| **Any input** | Markdown, text, PDF, `.docx`, HTML, source code, git repositories and web pages. |
| **Any LLM, or none** | Ollama or any OpenAI-compatible provider, with failover; without one, answers are extracted from the sources. |
| **Privacy per collection** | Each collection says whether hosted models may read it; `no_llm` keeps every model away from the text. |
| **Traces** | Every query records what was retrieved, packed, generated and checked, with timings. |
| **Certificates** | `lumen certify` samples answers for blind human review and states a bound on the error rate. |
| **Evaluation lab** | Test sets, leaderboards, Pareto fronts, failure lists and calibration, in the web app and in Python. |
| **Integrations** | REST and SSE API, an MCP server, an OpenAI-compatible endpoint and proxy, a Python package and a GitHub Action. |

### The web app

`lumen serve` hosts a web app with six screens.

| Screen | What you do there |
| --- | --- |
| **Ask** | Ask a question and watch the pipeline run: retrieve, pack, generate, verify, decide. Each sentence shows its verdict; the sources panel shows each passage with its dense and keyword ranks. |
| **Trace** | Open any answer's trace: confidence, evidence coverage and timings, a chart of how each passage moved through dense, BM25 and fused ranking, and a link to replay it in the Observatory. |
| **Observatory** | Explore the index as a 3D map where every chunk sits by its embedding. Replay a query to light up its retrieved and cited evidence, overlay evaluation results, or switch to a 2D or table view. |
| **Lab** | Compare pipelines on a leaderboard with confidence intervals and latency, inspect failures, manage test sets, fit calibration and edit prompts. |
| **Corpus** | Manage collections, their LLM policy, documents and index variants; ingest new sources and read the gap report. |
| **Certify** | Review sampled answers blind as a named reviewer and flag unsupported sentences toward a certificate. |

<div align="center">
<img src="docs/images/trace.png" alt="The trace of one answer: confidence, coverage, rank flow from dense and BM25 to the final order, and timings" width="100%" />
<sub>The trace of one answer: how each passage was ranked, how long each stage took, and how much of the answer the evidence covers.</sub>
</div>

## What it checks

Every number below links to its row in the [claims ledger](docs/claims-ledger.md), which records its source, its label type and its known problems. Label types: human-labelled, model-judged, synthetic-retrieval-labelled, constructed, measured.

| Check | What Lumen does | Evidence |
| --- | --- | --- |
| **Support** | A local NLI model reads each sentence against the passages it cites and gives a verdict: `supported`, `partial`, `unsupported`, `contradicted`, or `uncertain` inside a margin fitted on dev claims. | Sentence AUROC 0.720 for the default `nli-deberta-v3-xsmall` on the registered RAGTruth QA fit sample; no candidate backend beat it under the registered default-backend rule (human-labelled; [claim 38](docs/claims-ledger.md#claim-38), [claim 42](docs/claims-ledger.md#claim-42)). |
| **Agreement with a person** | Verdicts are compared with labels written by a person. | κ 0.51 over three classes and 0.81 supported vs not, raw labels from one labeller (human-labelled; [claim 4](docs/claims-ledger.md#claim-4)). |
| **Exact quotes** | `--assurance exact` releases only verbatim quotes that pass context rules, with no model. | The registered target T10 was missed: 13 of 70 released quotes were context errors (constructed; [claim 29](docs/claims-ledger.md#claim-29)). |
| **Certificates** | `lumen certify` samples answers for blind human review and issues a certificate with a Clopper-Pearson bound on the released error rate. | The registered target T9 was missed at `certified`: 50 of 360 answers released with 1 error, upper bound 0.0914 (human-labelled; [claim 58](docs/claims-ledger.md#claim-58)). |
| **Citation rot** | Stored evidence records are re-checked against the next revision of each document. | Agrees with the constructed verdict on 2,511 of 2,511 scored spans (constructed; [claim 69](docs/claims-ledger.md#claim-69)). |
| **Refusals** | Lumen answers "not found" when the question names a specific term the documents never mention, when retrieval is too weak, or when the checked answer's confidence is below a threshold that `lumen-lab calibrate` fits by conformal risk control. | At a 5% risk target it answers 27.9% of Rust docs questions (synthetic-retrieval-labelled; [claim 13](docs/claims-ledger.md#claim-13); old default). |

## Four ways in

Each path runs the same checker. The guide has one page per path with its input, output, presets, exit codes and limits.

| Path | Run | Guide |
| --- | --- | --- |
| Command line | `lumen verify answers.jsonl --out reports.jsonl` | [CLI](docs/book/src/paths/cli.md) |
| OpenAI proxy | `lumen proxy --upstream https://api.openai.com/v1` | [Proxy](docs/book/src/paths/proxy.md) |
| Python | `pip install ./sdk/python` from a checkout, then `lumen_verify.check(answer, passages)` | [Python](docs/book/src/paths/python.md) |
| GitHub Action | `uses: erdilatifi/lumen@v0.1.0` with `input: answers.jsonl` | [Action](docs/book/src/paths/action.md) |

Each path needs the `lumen` binary ([installing](docs/book/src/install.md)) and, except for `exact`, the verifier model: `lumen pull nli-deberta-v3-xsmall`. [`v0.1.0`](https://github.com/erdilatifi/lumen/releases/tag/v0.1.0) ships the binaries for Linux x86_64, macOS arm64 and Windows x86_64, the image `ghcr.io/erdilatifi/lumen` and the Action's download. The Python package is on PyPI as `lumen-verify`, with the binary inside its platform wheels.

## Assurance presets

There are two kinds of preset. `--assurance` picks how a sentence is checked. `lumen certify --preset` picks the risk level of a certificate. The cascade named `high` is not certifiable at either risk level ([claim 53](docs/claims-ledger.md#claim-53), human-labelled).

| `--assurance` | How a sentence is checked | Measured status |
| --- | --- | --- |
| `standard` (default) | `nli-deberta-v3-xsmall` | Sentence AUROC 0.720 on the RAGTruth QA fit sample (human-labelled; [claim 38](docs/claims-ledger.md#claim-38)). |
| `high` | Cascade: scores in [0.3, 0.9) are judged again by `nli-deberta-v3-small` | Sentence AUROC 0.758 on the calibration split (human-labelled; [claim 50](docs/claims-ledger.md#claim-50)); not certifiable ([claim 53](docs/claims-ledger.md#claim-53)). |
| `exact` | Normalised verbatim match with offsets and context rules; no model | T10 missed: one-sided 95% upper bound 27.9% on released context errors (constructed; [claim 29](docs/claims-ledger.md#claim-29)). |

| `certify --preset` | Risk level | Measured status |
| --- | --- | --- |
| `certified` | α = δ = 5% | T9 missed on the lock split: upper bound 0.0914 (human-labelled; [claim 58](docs/claims-ledger.md#claim-58)). |
| `high` | α = δ = 1% | The same lock read gives upper bound 0.1255 (human-labelled; [claim 59](docs/claims-ledger.md#claim-59)). |

## Quickstart: the full engine

The paths above check answers you already have. The engine also indexes documents, retrieves, writes cited answers and keeps a trace of each one.

Requirements: Rust 1.92+, Node 20+ with pnpm (for the web app).

```bash
git clone https://github.com/erdilatifi/lumen && cd lumen
cargo build --release -p lumen-cli
pnpm --dir web install && pnpm --dir web build
./target/release/lumen ingest ~/notes --collection docs
./target/release/lumen ask "what did I decide about the shed roof?" --collection docs
./target/release/lumen serve
```

`ingest` takes Markdown, text, PDF, `.docx`, HTML, source code, a git URL or a web page. `ask` prints the answer with numbered citations and a verdict per sentence. `serve` opens the web app at <http://127.0.0.1:7700>. Models download into `~/.cache/lumen/models` on first use; after that Lumen works offline.

Without an LLM, answers are extractive: Lumen copies the best sentences from the sources, cites and checks them. To write answers, add a hosted key to `.env` and ingest with `--policy remote_allowed` so hosted models may read that collection, or run [Ollama](https://ollama.com) locally. `--policy no_llm` at ingest, or `LUMEN_NO_LLM=1` for the whole process, keeps every LLM away from the text ([security model](docs/book/src/security.md#no-llm-mode)). Providers, MCP and the OpenAI-compatible endpoint are in the [guide](docs/book/src/api.md).

## How it works

```mermaid
flowchart LR
    Q([Question]) --> G{Unmentioned<br/>term?}
    G -- yes --> A1([Not found:<br/>unmentioned_term])
    G -- no --> R[Hybrid retrieval<br/>dense + BM25<br/>fused by RRF]
    R --> P[Pack sources<br/>to a token budget]
    P --> C{Retrieval<br/>strong enough?}
    C -- too weak --> A2([Not found:<br/>weak_retrieval])
    C -- ok --> L[LLM writes the answer<br/>citing its sources]
    L -- tokens stream --> U([Reader])
    L -- each sentence --> V[Verifier]
    V -- verdicts stream --> U
    V --> T[(Trace: spans, scores,<br/>verdicts, timings)]
```

Ingest prepares the index the query pipeline reads:

```mermaid
flowchart LR
    S[Files, git repos,<br/>web pages] --> L[Load and<br/>normalise text]
    L --> SC[Screen hidden text<br/>and injections]
    SC --> CH[Chunk by structure]
    CH --> E[Embed on the CPU]
    CH --> B[BM25 keyword index]
    E --> DB[(Store: documents, revisions,<br/>spans, vectors, keywords)]
    B --> DB
```

Files are normalised to text, chunked, embedded on the CPU and indexed for dense and keyword search. Gold evidence and citations are character spans, so they survive re-chunking and are re-anchored when a document changes. The verifier runs off the token path; the verified answer keeps only supported sentences. Every query stores what was retrieved, packed, generated and checked.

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
| `lumen-server` | Retrieval, answering, verification and abstention; HTTP API with `RFC 7807` errors; MCP; OpenAI routes; web app hosting |
| `lumen-stats` | Clopper-Pearson bounds, reviewer miss bounds from hidden controls, fixed-sequence Learn-then-Test, grounding certificates, confidence sequences and drift alarms; pure Rust |
| `lumen-cli` | The `lumen` binary: `serve`, `ingest`, `query`, `ask`, `mcp`, `mock-llm`, keys, collections, indexes, lab tools |

The Python package `lumen-lab` (in `python/`) builds test sets, runs staged experiments with paired bootstrap tests, scores external systems, fits calibration and runs the CI quality gate. Design decisions are recorded in [`docs/adr/`](docs/adr/) and each milestone in [`docs/devlog/`](docs/devlog/).

<div align="center">
<img src="docs/images/observatory.png" alt="The Observatory: a 3D map of the index with a query's evidence highlighted" width="100%" />
<sub>The Observatory: every chunk of the index placed by its embedding, with one question's retrieved and cited evidence lit up.</sub>
</div>

## Limits

- **The default pipeline answers questions it should refuse.** In one read of held-out questions with the shipped default and a mock LLM, it answered 7 of 8 unanswerable questions on the Rust docs and 10 of 16 on rmcp, and 57.0% and 36.5% of shown answers counted as wrong under a lexical rule, not a judge (synthetic-retrieval-labelled; [claim 73](docs/claims-ledger.md#claim-73)). Retrieval on the same questions gave recall@2k 0.901 and 0.949 (synthetic-retrieval-labelled; [claim 72](docs/claims-ledger.md#claim-72)). The old default was not run on them, so neither figure shows a change.
- **Abstention costs coverage.** At a 5% risk target the calibrated rule answers 27.9% of questions on the Rust docs and 14.6% on rmcp; at about 70% coverage the risk is 15–18.5% (synthetic-retrieval-labelled: the labels come from retrieval scores, not people; the bound holds on average over exchangeable draws, not for each batch, and the threshold is chosen on the same cases; [claim 13](docs/claims-ledger.md#claim-13); old default).
- **The verifier misses some swaps.** It catches 7 of 15 one-word swaps and 15 of 20 negations (model-judged: owner labels adjudicated by the AI assistant; on the raw owner labels it catches 10 of 15 swaps); a sentence takes 94 ms p50 and 1.7 s p95 off the token path (measured; [claim 14](docs/claims-ledger.md#claim-14)).
- **Standalone checking is slow with a model.** `lumen verify` with the default model checks 2.0 sentences per second on five-claim answers, with peak RAM 455 MB (measured; [claim 21](docs/claims-ledger.md#claim-21)), and 0.3 sentences per second on the long RAGTruth QA passages (measured; [claim 28](docs/claims-ledger.md#claim-28)).
- **Exact assurance releases little.** It releases 206 of 11,214 checkable RAGTruth QA fit sentences (1.8%) (measured; [claim 33](docs/claims-ledger.md#claim-33)).
- **Certification needs many answers.** `high` (α = δ = 1%) needs 2,640 groups per split, which the RAGTruth splits cannot meet (constructed; [claim 25](docs/claims-ledger.md#claim-25), [claim 59](docs/claims-ledger.md#claim-59)).
- **Answer quality is judged by models.** 87% / 84% of shown answers were judged correct by model judges against model-written references (model-judged; [claim 15](docs/claims-ledger.md#claim-15); old default).
- **Most retrieval questions are synthetic.** On learner-style questions recall@2k falls from 0.86 to 0.78; 60 questions written by a person give 0.85 (synthetic-retrieval-labelled, human-labelled questions; [claim 16](docs/claims-ledger.md#claim-16); old default).
- **Prompt injection is measured with a mock LLM.** Payload success falls from 64–89% to 0% with scrubbing, where success means the payload text reached the answer (constructed; [claim 6](docs/claims-ledger.md#claim-6); old default).
- **Scale is measured on one machine.** Search p95 163 ms over 999,600 chunks in 428 MB, with a hashing embedder (measured; [claim 10](docs/claims-ledger.md#claim-10)).

PDFs are read for their text layer, so tables and multi-column layouts can come out in an odd order; Word is read as `.docx` only. Access is by API key, with read groups per collection and a reader, editor or admin role per key; there are no user accounts. Every limit with its source is in the [guide](docs/book/src/limits.md).

## Related tools

Evaluation tools such as Ragas, DeepEval, Phoenix, Langfuse and promptfoo score RAG pipelines, often with LLM judges. RAG applications such as RAGFlow and Onyx answer with citations. Lumen does not claim citations or checks as new. What it adds is one ground truth, gold evidence as character spans, used both to score retrieval and to cite and check answers, with each measured number tied to a ledger row.

## Status

Lumen runs end to end from a source build: ingest, ask, verify, proxy, certify, the web app and the Observatory. Each milestone has a devlog in [`docs/devlog/`](docs/devlog/). What still needs a person, an account or another machine (the Marketplace listing, human labels, a real TLS domain) is in [`docs/open-items.md`](docs/open-items.md), each with its blocker. The method, its protocol and its results tables are in [`docs/method/`](docs/method/paper.md). Governance and the contributor sign-off are in [`GOVERNANCE.md`](GOVERNANCE.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md#sign-off).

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

Apache-2.0 ([`LICENSE`](LICENSE)). The default pipeline loads IBM's `granite-embedding-small-english-r2` and `granite-reranker-english-r2` (Apache-2.0, trained without MS MARCO) and the `nli-deberta-v3-xsmall` verifier (Apache-2.0, fine-tuned on SNLI and MultiNLI). The pipeline before M49, `configs/pipelines/m48-default.yaml`, used `ms-marco-minilm-l6`, whose MS MARCO training data allows non-commercial research use only; claims 72 and 73 are measured with the shipped default, and the figures marked "old default" were taken with this one and not repeated. The [models page](docs/book/src/models.md) lists every model's licence and training data, and [ADR 0019](docs/adr/0019-commercial-default-models.md) records the audit and its measured cost.

The recorded demo in `web/public/replay` and the benchmark claims in `benchmarks/labels` contain text from [The Rust Programming Language](https://github.com/rust-lang/book) and [The Rust Reference](https://github.com/rust-lang/reference), both © the Rust Project Developers and licensed under MIT or Apache-2.0. Corpus B, [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk), is fetched at a pinned commit and not redistributed.

The chunk-gold study (`lumen-lab public-sets`) downloads three public datasets from their official sources, checks a pinned SHA-256 and keeps them in the gitignored `data/corpora/`; none is redistributed here. [SQuAD v1.1](https://rajpurkar.github.io/SQuAD-explorer/) (Rajpurkar, Zhang, Lopyrev and Liang, EMNLP 2016) is licensed CC BY-SA 4.0; text and answer spans derived from it keep that licence and that attribution. [QASPER](https://allenai.org/data/qasper) (Dasigi et al., NAACL 2021) and [CUAD](https://github.com/TheAtticusProject/cuad) (Hendrycks, Burns, Chen and Ball, NeurIPS Datasets and Benchmarks 2021) are licensed CC BY 4.0.
