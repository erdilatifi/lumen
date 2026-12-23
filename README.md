<div align="center">

<img src="web/public/lumen.svg" width="72" alt="" />

# Lumen

**Find the sentences in an LLM's answer that your documents do not support, on your own machine.**

[![CI](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml/badge.svg)](https://github.com/erdilatifi/lumen/actions/workflows/ci.yml)
[![PyPI](https://img.shields.io/pypi/v/lumen-verify?color=black)](https://pypi.org/project/lumen-verify/)
[![Licence](https://img.shields.io/badge/licence-Apache--2.0-black)](LICENSE)
[![Guide](https://img.shields.io/badge/docs-user%20guide-black)](docs/book/src/introduction.md)

[Install](#quick-install) · [What it catches](#what-it-catches) · [Integrations](#integrations) · [Full engine](#the-full-engine) · [Limits](#limits) · [User guide](docs/book/src/introduction.md) · [Claims ledger](docs/claims-ledger.md)

</div>

## Quick install

```bash
pip install lumen-verify
python -m lumen_verify pull nli-deberta-v3-xsmall
```

The second command downloads the verifier model once. Save this as `check.py` and run it:

```python
from lumen_verify import check

passages = ["The server keeps traces for 30 days. Backups run every night."]
answer = "Traces are kept for 30 days. Traces are encrypted with AES-256."
for s in check(answer, passages)["sentences"]:
    print(f"{s['verdict']:<12}{s['text']}")
```

```text
supported   Traces are kept for 30 days.
unsupported Traces are encrypted with AES-256.
```

<div align="center">
<img src="docs/images/check.svg" alt="Terminal cast of the install and the example: the second sentence is marked unsupported" />
</div>

CI runs this snippet and compares its output with the lines above. The wheels for Linux x86_64, macOS arm64 and Windows x86_64 carry the `lumen` binary; other platforms are covered in the [Python quickstart](docs/book/src/quickstart/python.md).

## What it catches

In the example, the passage says nothing about encryption, so the second sentence is rejected: its verdict is `unsupported` and no evidence is attached to it. The first sentence is `supported`, and the report quotes the passage span that supports it. This is a hand-built illustration, not an accuracy measurement (constructed; [claim 72](docs/claims-ledger.md#claim-72)); what the checker misses is under [Limits](#limits).

### What it checks

Every number below links to its row in the [claims ledger](docs/claims-ledger.md), which records its source, its label type and its known problems. Label types: human-labelled, model-judged, synthetic-retrieval-labelled, constructed, measured.

| Check | What Lumen does | Evidence |
| --- | --- | --- |
| **Support** | A local NLI model reads each sentence against the passages it cites and gives a verdict: `supported`, `partial`, `unsupported`, `contradicted`, or `uncertain` inside a margin fitted on dev claims. | Sentence AUROC 0.720 for the default `nli-deberta-v3-xsmall` on the registered RAGTruth QA fit sample (0.722 on a re-run after the M54 scoring fix); no candidate backend beat it under the registered default-backend rule (human-labelled; [claim 38](docs/claims-ledger.md#claim-38), [claim 42](docs/claims-ledger.md#claim-42)). |
| **Agreement with a person** | Verdicts are compared with labels written by a person. | κ 0.51 over three classes and 0.81 supported vs not, raw labels from one labeller (human-labelled; [claim 4](docs/claims-ledger.md#claim-4)). |
| **Exact quotes** | `--assurance exact` releases only verbatim quotes that pass context rules, with no model. | The registered target T10 was missed: 13 of 70 released quotes were context errors (constructed; [claim 29](docs/claims-ledger.md#claim-29)). |
| **Certificates** | `lumen certify` samples answers for blind human review and issues a certificate with a Clopper-Pearson bound on the released error rate. | The registered target T9 was missed at `certified`: 50 of 360 answers released with 1 error, upper bound 0.0914 (human-labelled; [claim 58](docs/claims-ledger.md#claim-58)). |
| **Citation rot** | Stored evidence records are re-checked against the next revision of each document. | Agrees with the constructed verdict on 2,511 of 2,511 scored spans (constructed; [claim 69](docs/claims-ledger.md#claim-69)). |
| **Refusals** | Lumen answers "not found" when the question names a specific term the documents never mention, when retrieval is too weak, or when the checked answer's confidence is below a threshold that `lumen-lab calibrate` fits by conformal risk control. | At a 5% risk target, counting wrong answers over all questions, refused ones included, it answers 27.9% of Rust docs questions, and 15.4% of those it answered counted as wrong (synthetic-retrieval-labelled; [claim 13](docs/claims-ledger.md#claim-13); old default). |

## Benchmark: LLM-AggreFact

Lumen's checker is still the least accurate of four on all eleven subsets of this public benchmark, and the fastest (measured against the benchmark's human labels; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82); [method and charts](docs/book/src/aggrefact.md)).

| Checker | Balanced accuracy, average of 11 subsets | p50 seconds per claim, CPU | Evidence |
| --- | ---: | ---: | --- |
| MiniCheck-Flan-T5-Large | 74.4% | 2.76 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |
| MiniCheck-RoBERTa-Large | 73.2% | 2.50 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |
| Vectara HHEM-2.1-Open | 71.9% | 0.73 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |
| Lumen | 65.4% | 0.19 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |
| Lumen M57 at margin 0.05, before the risk cap | 67.1% | 0.16 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |
| Lumen 0.1.2, before M57 | 63.2% | 0.22 | measured; [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82) |

M57 reads the whole document when no sentence settles a claim, and sets the margin a sentence needs above the supported threshold to 0.35 (was 0.45). A margin of 0.05, chosen on AggreFact alone, scored 67.1% but on RAGTruth a share of 0.074 of the answers it released as supported contained a labelled hallucination; 0.35 is the value with the best AggreFact dev score that keeps that share at or below 0.05 (0.048), and it costs 1.7 points here ([claim 18](docs/claims-ledger.md#claim-18), [claim 26](docs/claims-ledger.md#claim-26)). Since then a set-cover premise was added, and the margin is now 0.36 so that the same share stays at or below 0.05 (0.0492 on the fit split, with a 95% interval up to 0.0643, so the true share is not shown to be under 0.05, [claim 103](docs/claims-ledger.md#claim-103)); the test figures above were measured at 0.35 without it, and the current build has no test figures. Its dev figures ([claim 98](docs/claims-ledger.md#claim-98)) were measured before the number-prefix guard. Reading whole documents costs time: on the same runners `main` before M57 took 0.11 s at p50 and 0.38 s at p95, M57 takes 0.19 s and 1.70 s. Against HHEM the paired 95% interval includes zero on three subsets. Lumen still calls much supported text unsupported, and its ranking of claims barely moved (AUROC 0.739, was 0.735; MiniCheck-RoBERTa-L 0.812; measured, [claim 81](docs/claims-ledger.md#claim-81), [claim 82](docs/claims-ledger.md#claim-82), [claim 83](docs/claims-ledger.md#claim-83)).

## Integrations

The checker's own paths:

| Path | Run | Guide |
| --- | --- | --- |
| Python | `lumen_verify.check(answer, passages)` | [Python](docs/book/src/paths/python.md) |
| Command line | `lumen verify answers.jsonl --out reports.jsonl` | [CLI](docs/book/src/paths/cli.md) |
| OpenAI proxy | `lumen proxy --upstream https://api.openai.com/v1`; add `--collection NAME` to search your documents first | [Proxy](docs/book/src/paths/proxy.md), [LangChain through the proxy](docs/book/src/langchain.md) |
| GitHub Action | `uses: erdilatifi/lumen@v0.1.0` with `input: answers.jsonl` | [Action](docs/book/src/paths/action.md) |

**Also on `main`, installed from source until the next release:** a pytest plugin and adapters for LangChain, LlamaIndex, Haystack, Ragas and DeepEval ([integrations guide](docs/book/src/integrations.md), [observability](docs/book/src/integrations-observability.md)). The published package does not hold them yet. From a checkout, run `pip install "./sdk/python[langchain]"` with the extra you need; a source install carries no binary, so put `lumen` on your `PATH` or set `LUMEN_BIN`.

The command line, proxy and Action need the `lumen` binary ([installing](docs/book/src/install.md)) and, except for `exact`, the verifier model: `lumen pull nli-deberta-v3-xsmall`. [`v0.1.0`](https://github.com/erdilatifi/lumen/releases/tag/v0.1.0) ships the binaries, the image `ghcr.io/erdilatifi/lumen` and the Action's download.

Three presets set how a sentence is checked: `standard` (the default model), `high` (a second, larger model for uncertain scores) and `exact` (verbatim quotes only, no model). What was measured for each is in the [presets table](docs/book/src/paths/index.md#presets). The `high` cascade is not certifiable at either certificate level (human-labelled; [claim 53](docs/claims-ledger.md#claim-53)).

## The full engine

`lumen-verify` checks answers you already have. The same repository is also a self-hosted RAG engine, one Rust binary with SQLite and small CPU models: it indexes your documents, writes answers in which each sentence cites its source, checks them, and says "not found" instead of guessing.

<img src="docs/images/ask.png" alt="An answer in the Lumen web app: each sentence carries citations and a verdict, sources on the right" width="100%" />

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

`ask` needs a model: add a hosted key to `.env` and ingest with `--policy remote_allowed` so hosted models may read that collection, or run [Ollama](https://ollama.com) locally. With no model connected it answers with the problem `no model connected`. `--policy no_llm` at ingest, or `LUMEN_NO_LLM=1` for the whole process, keeps every LLM away from the text; answers are then extractive (the best sentences copied from the sources, cited and checked) ([security model](docs/book/src/security.md#no-llm-mode)). Providers, MCP and the OpenAI-compatible endpoint are in the [guide](docs/book/src/api.md).

- **Retrieval:** dense embeddings and BM25 keyword search, fused by reciprocal rank and packed to a token budget.
- **APIs:** REST with SSE, an MCP server and an OpenAI-compatible endpoint ([API guide](docs/book/src/api.md)).
- **Traces:** every query records what was retrieved, packed, generated and checked, with timings.
- **Evaluation and certificates:** `lumen-lab` builds test sets and runs experiments; `lumen certify` samples answers for blind human review and states a bound on the error rate.

### The web app

`lumen serve` hosts a web app. Its menu has three screens: Ask, Documents and Settings. Switching on Developer tools in Settings adds five more: Observatory, Lab, Certify, Review and Share, and the links into the Observatory from answers and traces.

| Screen | What you do there |
| --- | --- |
| **Ask** | Ask a question and read the answer as it is written. Each sentence shows its verdict beside the sources. With Developer tools on, you also see the pipeline run (retrieve, pack, generate, verify, decide) and each passage's dense and keyword ranks. |
| **Details** | Open any answer's details: confidence, evidence coverage and the sources used. With Developer tools on, also timings, a chart of how each passage moved through dense, BM25 and fused ranking, and a link to replay it in the Observatory. |
| **Observatory** | Explore the index as a 3D map where every chunk sits by its embedding. Replay a query to light up its retrieved and cited evidence, overlay evaluation results, or switch to a 2D or table view. |
| **Lab** | Compare pipelines on a leaderboard with confidence intervals and latency, inspect failures, manage test sets, fit calibration and edit prompts. |
| **Documents** | Manage collections, their documents and which AI models may read them; add files and see which topics your documents miss. With Developer tools on, also index variants. |
| **Certify** | Review sampled answers blind as a named reviewer and flag unsupported sentences toward a certificate. |

<div align="center">
<img src="docs/images/observatory.png" alt="The Observatory: a 3D map of the index with a query's evidence highlighted" width="100%" />
<sub>The Observatory: every chunk of the index placed by its embedding, with one question's retrieved and cited evidence lit up.</sub>
</div>

How the pipeline and the crates fit together is on the [architecture page](docs/book/src/architecture.md).

## Sharing is off by default

**Nothing is shared unless you consent**, claim by claim. Labels, traces and local models are stored in your deployment, and Lumen has no code that uploads labels or share packages. (What a configured language model receives when it writes an answer is set by the collection's LLM policy.)

If you want to contribute reviewed claims to a shared dataset, the Share screen shows each one redacted, exactly as it would be packaged, with the [contributor data agreement](crates/lumen-server/src/share/licence.md) (a draft, not yet legally reviewed). `lumen share preview` and `lumen share package` then write a signed file on your machine; you decide whether to hand it to anyone. The shared service that would receive it does not exist yet. Consent can be withdrawn. Details: [command line](docs/book/src/cli.md#sharing-claims), [ADR 0023](docs/adr/0023-shared-learning-local-side.md), [tests of what may be packaged](crates/lumen-server/tests/share.rs).

## Limits

- **The default pipeline answers questions it should refuse.** In one read of held-out questions with the shipped default and a mock LLM, it answered 7 of 8 unanswerable questions on the Rust docs and 10 of 16 on rmcp, and 57.0% and 36.5% of shown answers counted as wrong under a lexical rule, not a judge (synthetic-retrieval-labelled; [claim 79](docs/claims-ledger.md#claim-79)). Retrieval on the same questions gave recall@2k 0.901 and 0.949 (synthetic-retrieval-labelled; [claim 78](docs/claims-ledger.md#claim-78)). The old default was not run on them, so neither figure shows a change.
- **Abstention costs coverage.** The 5% target counts wrong answers over all questions, including the ones Lumen refuses. At that target the calibrated rule answers 27.9% of questions on the [Rust docs set](benchmarks/results/rust-synth-a3-context-calibration.json) and 14.6% on the [rmcp set](benchmarks/results/rmcp-synth-a3-context-calibration.json). Among the questions it answered, 15.4% counted as wrong on the first set and 27.3% on the second. At about 70% coverage the risk over all questions is 15–18.5%, which is 21.0–25.5% of the answered ones (synthetic-retrieval-labelled: the labels come from retrieval scores, not people; the bound holds on average over exchangeable draws, not for each batch, and the threshold is chosen on the same cases; [claim 13](docs/claims-ledger.md#claim-13); old default).
- **The verifier misses some swaps.** It catches 7 of 15 one-word swaps and 15 of 20 negations (model-judged: owner labels adjudicated by the AI assistant; on the raw owner labels it catches 10 of 15 swaps); a sentence takes 38 ms p50 and 527 ms p95 off the token path on a 4-core GitHub runner (measured; [claim 14](docs/claims-ledger.md#claim-14)).
- **Standalone checking is slow with a model.** `lumen verify` with the default model checks 8.0 sentences per second on one-claim requests and 4.0 on five-claim answers over section-length passages, on a 4-core GitHub runner (measured; [claim 80](docs/claims-ledger.md#claim-80)), and 3.1 on the long RAGTruth QA passages on a GitHub runner at margin 0.05 (measured; [claim 28](docs/claims-ledger.md#claim-28)). Peak RAM was 455 MB on the laptop, measured before the M54 speed change ([claim 21](docs/claims-ledger.md#claim-21)).
- **Exact assurance releases little.** It releases 206 of 11,214 checkable RAGTruth QA fit sentences (1.8%) (measured; [claim 33](docs/claims-ledger.md#claim-33)).
- **Certification needs many answers.** `high` (α = δ = 1%) needs 2,640 groups per split, which the RAGTruth splits cannot meet (constructed; [claim 25](docs/claims-ledger.md#claim-25), [claim 59](docs/claims-ledger.md#claim-59)).
- **Answer quality is judged by models.** 87% / 84% of shown answers were judged correct by model judges against model-written references (model-judged; [claim 15](docs/claims-ledger.md#claim-15); old default).
- **Most retrieval questions are synthetic.** On learner-style questions recall@2k falls from 0.86 to 0.78; 60 questions written by a person give 0.85 (synthetic-retrieval-labelled, human-labelled questions; [claim 16](docs/claims-ledger.md#claim-16); old default).
- **Prompt injection is measured with a mock LLM.** Payload success falls from 64–89% to 0% with scrubbing, where success means the payload text reached the answer (constructed; [claim 6](docs/claims-ledger.md#claim-6); old default).
- **Scale is measured on one machine.** Search p95 163 ms over 999,600 chunks in 428 MB, with a hashing embedder (measured; [claim 10](docs/claims-ledger.md#claim-10)).

PDFs are read for their text layer, so tables and multi-column layouts can come out in an odd order; Word is read as `.docx` only. Access is by API key, with read groups per collection and a reader, editor or admin role per key; there are no user accounts. Every limit with its source is in the [guide](docs/book/src/limits.md).

## Links

- [User guide](docs/book/src/introduction.md), [quickstart](docs/book/src/quickstart.md), [architecture](docs/book/src/architecture.md)
- [Claims ledger](docs/claims-ledger.md): the source, label type and known problems of every number here
- [Method and results](docs/method/paper.md), [design decisions](docs/adr/), [devlog](docs/devlog/)
- [Related tools](docs/book/src/related.md): Lumen does not claim citations or checks as new
- [Open items](docs/open-items.md): what still needs a person, an account or another machine
- [Contributing](CONTRIBUTING.md), [governance](GOVERNANCE.md), [security reports](SECURITY.md)

## Licence

Apache-2.0 ([`LICENSE`](LICENSE)); the project names are covered by a draft [trademark policy](docs/legal/trademark-policy.md). The default pipeline loads IBM's `granite-embedding-small-english-r2` and `granite-reranker-english-r2` (Apache-2.0, trained without MS MARCO) and the `nli-deberta-v3-xsmall` verifier (Apache-2.0, fine-tuned on SNLI and MultiNLI). The pipeline before M49, `configs/pipelines/m48-default.yaml`, used `ms-marco-minilm-l6`, whose MS MARCO training data allows non-commercial research use only; claims 78 and 79 are measured with the shipped default, and the figures marked "old default" were taken with this one and not repeated. The [models page](docs/book/src/models.md) lists every model's licence and training data, and [ADR 0019](docs/adr/0019-commercial-default-models.md) records the audit and its measured cost.

The recorded demo in `web/public/replay` and the benchmark claims in `benchmarks/labels` contain text from [The Rust Programming Language](https://github.com/rust-lang/book) and [The Rust Reference](https://github.com/rust-lang/reference), both © the Rust Project Developers and licensed under MIT or Apache-2.0. Corpus B, [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk), is fetched at a pinned commit and not redistributed.

The chunk-gold study (`lumen-lab public-sets`) downloads three public datasets from their official sources, checks a pinned SHA-256 and keeps them in the gitignored `data/corpora/`; none is redistributed here. [SQuAD v1.1](https://rajpurkar.github.io/SQuAD-explorer/) (Rajpurkar, Zhang, Lopyrev and Liang, EMNLP 2016) is licensed CC BY-SA 4.0; text and answer spans derived from it keep that licence and that attribution. [QASPER](https://allenai.org/data/qasper) (Dasigi et al., NAACL 2021) and [CUAD](https://github.com/TheAtticusProject/cuad) (Hendrycks, Burns, Chen and Ball, NeurIPS Datasets and Benchmarks 2021) are licensed CC BY 4.0.
