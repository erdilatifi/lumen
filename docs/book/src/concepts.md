# Concepts

## Spans

A span is a half-open range of Unicode code points into a document's normalised text: `(document, start, end)`, plus the document revision it points into. Rust, Python and the browser all count code points, so a span means the same text everywhere (ADR 0003).

Gold evidence, citations, chunk boundaries and evidence offsets are all spans. Gold evidence is not tied to a chunk, so it survives a change of chunker, embedder or reranker, and any retrieval system's output can be scored against it.

Normalisation is small: CRLF becomes LF, invisible format characters such as zero-width spaces and direction overrides are removed (the zero-width joiner stays, and so do the variation selectors of emoji and Japanese names), HTML becomes Markdown-like text with `#` headings, and Markdown and code are kept verbatim. There is no Unicode normalisation: NFC and NFD forms are different text.

The JSON test vectors in `conformance/vectors.json` pin all of this, with UTF-8 and UTF-16 offsets beside each code-point span for clients that count differently. Rust, Python and an independent JavaScript implementation pass them in CI; a new client can run them to check that it slices the same text.

## Budget tokens

Budgets are counted in word and punctuation units (`\w+|[^\w\s]`), not model tokens. A 2,000-token budget means the same thing for every chunker and embedder, so recall at a budget compares pipelines fairly. A 256-token chunk is about 300 to 350 WordPiece tokens.

## Revisions and re-anchoring

Re-ingesting a document with new content creates a new revision; identical content does not (ADR 0014). Spans name the revision they were measured against, and old revisions stay readable, so a trace's citations still highlight the text the answer saw.

Before any scoring run, gold spans on an old revision are re-anchored to the current text:

| Outcome | Meaning |
| --- | --- |
| `current` | the span already points into the current revision |
| `exact` | the span's text was found again; the closest match by surrounding context wins |
| `fuzzy` | the text changed a little and a close match was found |
| `stale` | the evidence is gone; the case is excluded and counted, never scored as a miss |

The server's remap endpoint combines a line diff with the anchor. The diff maps a span first; when it reports the span changed but the span's text still appears verbatim inside the changed range, the span lands on that text, and when it reports the span stale the anchor is tried and kept only if it lands on text the diff marks as new. Accuracy on real revisions is in `benchmarks/results/m24-real-edit-reanchoring.md`.

Indexes record the revision of each document they chunked and are reported as `outdated` once a document moves on. `lumen gc` removes revisions older than 30 days that no eval case or trace refers to.

## Retrieval

The default pipeline (`configs/pipelines/default.yaml`) splits documents into 256-token recursive chunks with 32 tokens of overlap and a short context header, embeds them with `granite-embedding-small-english-r2`, and fuses dense and keyword (BM25) results with reciprocal rank fusion. An optional cross-encoder reranks the top results. The packer then fills the token budget in rank order.

## Answers and citations

The generator receives numbered sources and must cite them as `[S1]`, `[S2]`. Each answer sentence is attached to the citation tags written with it, including tags written after the full stop (ADR 0010).

## Verification

While the answer streams, each sentence is checked against the passages it cites by a local NLI model (`nli-deberta-v3-xsmall`), off the token path. The verdict is `supported`, `partial`, `unsupported` or `contradicted`. A guard marks a sentence `contradicted` when it matches an evidence window except for one swapped content word or a dropped or added negation, and downgrades a `supported` sentence to `partial` when its numbers are missing from the cited passages, or its names and identifiers are missing from the cited chunks. Against 100 claims labelled by the owner the verifier reaches κ 0.51 over three classes and 0.81 for supported vs not; see [Limits](limits.md).

### Checking an answer from elsewhere

`lumen verify` and `POST /v1/verify` run the same checks through the `lumen-verify` crate on an answer and passages you supply, and give each sentence one of five verdicts: `supported`, `partial`, `unsupported`, `contradicted` or `uncertain`. A sentence entailed only just above the supported threshold is `uncertain` with reason `low_margin`; the margin is 0.36 for NLI models, the smallest step above M57's 0.35 that keeps at most 5% of answers released with a `supported` sentence wrong on the RAGTruth QA fit split with the set-cover premise (`benchmarks/results/r1b-risk-cap.md`), and 0.30 for `lexical`, an exploratory fit on 100 dev claims labelled by one person. A sentence with no checkable content ("Thanks!") and an answer that is not English are `uncertain` too, without a model call. Verdicts carry reasons and evidence offsets in code points that slice the passages exactly as sent; the format is in `docs/verify-format.md`. The answer engine does not apply the margin.

A long sentence checked clause by clause scores its weakest clause and takes its evidence from the clauses, so a numbered claim held by its clauses stays supported.

With `--assurance exact` no model runs. A sentence is `supported` only when its words appear verbatim in a passage (after folding quotes, dashes, invisible characters and whitespace) and no context rule fires on any occurrence: the match must be a whole passage sentence, and nothing around it may attribute, condition, negate, refute or limit it, or name a different entity. Everything else is `uncertain` with `not_verbatim` or a `context_*` reason; the score is 1 when the words were found and 0 when not. A pure-Python re-checker gives the same report for every request, so a third party can check a release without Lumen. The rules missed their pre-registered target (see [Limits](limits.md)), so a released quote is evidence, not a guarantee.

## Abstention

Lumen answers "not found" instead of guessing, for one of six reasons:

| Reason | When |
| --- | --- |
| `no_evidence` | retrieval returned nothing usable, or the generator found nothing in the passages to answer with |
| `weak_retrieval` | the top retrieval score is below the retrieval floor (`retrieval_floor`, 0.35 by default), checked before generation |
| `unmentioned_term` | the question names a specific term (an identifier such as `select_related`, `useEffect` or `std::variant`, a dotted path, a code with digits, or a capitalised name such as Kubernetes) that no retrieved passage and no keyword match in the collection contains |
| `unsupported_answer` | the checked answer's confidence is below the calibrated threshold, or, in strict mode, not one of its sentences is supported |
| `off_topic` | the supported sentences do not answer the question: the cross-encoder's best relevance score is below `verify.relevance_min` |
| `missing_slot` | the question asks for a value of a given kind (a version, number, date, size, path and so on) and the evidence holds none |

`unmentioned_term` runs before generation, so a question about something the documents never mention is refused without calling the LLM. It looks at identifiers and at capitalised names that do not start a sentence, so "How does Kubernetes autoscaling work?" is refused by a collection that never says Kubernetes. Lowercase topic words are left to the retrieval threshold, because a collection can discuss a topic without the question's exact word.

### Verified answers

With `verify.strict: true` (the default) the final answer keeps only the sentences the verifier marked `supported`. The `done` event carries a `status`, the full draft `answer` and the `verified_answer`. `verified` means only checked sentences are shown; `provisional` means the verifier did not run, and the text is shown with the prefix "Unverified draft: unsupported sentences are not removed."; `abstained` shows the refusal; `failed` shows an error. The CLI, the MCP tool and both forms of the OpenAI endpoint return only that final text; a streaming OpenAI call sends it in one chunk when checking is done. The web app shows the draft while it streams, then the final text, and keeps withheld sentences and refused drafts behind a control marked unverified.

The confidence threshold behind `unsupported_answer` comes from conformal risk control on a labelled calibration set, for a chosen risk target, counted as wrong answers over all questions, refused ones included, so the share among answered questions is higher: `lumen-lab calibrate` fits it and sends it to the server (`PUT /v1/calibration`), which keeps it for one collection or as the default. Until a collection is calibrated, Lumen uses fixed defaults (threshold 0.5) and `GET /v1/calibration` reports `"calibrated": false`. A low risk target costs coverage: on the current synthetic labels, a 5% target answers only a minority of questions ([Limits](limits.md)).

#### Two ways to count risk

`--risk` on `calibrate` and `calibrate-answers` picks what the target counts. The calibration stores it as `risk_kind`; a calibration without the field is `marginal`.

- `marginal` (default): wrong answers over all questions, refused ones included, with conformal risk control. The bound holds on average over calibration sets and new questions. It says nothing about how often an answered question is wrong, which can be much higher.
- `selective`: wrong answers over answered questions. This is not conformal prediction. It tests thresholds in a fixed order, from strict to loose, with an exact binomial test and stops at the first one that fails. If the calibration questions and later questions are independent draws from the same distribution, then with at least 95% probability over the calibration set, the share of wrong answers among answered questions at the chosen threshold is at most the target.

The order of the thresholds comes from the half of the data used to fit the confidence model, not from the half used to test them. Only the chosen threshold carries the guarantee: the upper bounds drawn along the curve hold one point at a time.

A selective calibration can find no threshold, for example when there are too few calibration questions (a 5% target needs at least 59 answered ones with no error) or the answers are not good enough. The command then says so and stores threshold 1.0 with coverage 0, so Lumen refuses the questions of that collection. Both commands write this result to the server like any other.

## Traces

Every query stores a trace: the retrieved and packed passages, the scores at each stage, the answer, the claim checks and the timings. A trace can be replayed in the Observatory and promoted to an eval case (`lumen lab promote <trace>`), which turns a real question into gold evidence.
