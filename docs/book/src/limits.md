# Limits

What Lumen does not do yet, and where its numbers are weaker than they look. The sources named here are in the repository.

## Measurement

- **Abstention costs coverage.** With a 5% risk target, the calibrated rule answers 27.9% of questions on the Rust Book and Reference (risk 4.3%) and 14.6% on the rmcp code base (risk 4.0%). At about 70% coverage the risk is 15.0% and 18.5%. The labels are synthetic questions scored by retrieval (recall ≥ 0.5 counts as good); no answer was judged by a person. Sources: `benchmarks/results/*-a3-context-calibration.json`, `docs/devlog/M4.md`.
- **The verifier agrees with people only moderately over three classes.** On 100 claims labelled by the owner, raw labels, `nli-deberta-v3-xsmall` with the guard reaches κ 0.51 [0.39, 0.62] over three classes and 0.81 [0.68, 0.92] for supported vs not (`m22-verifier-human-raw.md`). After the AI coding assistant changed 24 of those labels against the written rules while it could see the construction labels, the same verifier reaches 0.79 [0.68, 0.88] and 0.85; that figure is model-adjudicated, not a blind human measure.
- **The verifier still misses some one-word swaps.** On the adjudicated labels it catches 7 of 15 swapped claims and reads 15 of 20 negations correctly. The guard contradicts a claim that matches its evidence except for one swapped content word or a dropped or added negation, and downgrades a supported claim whose numbers are missing from its premise sentences or whose names and identifiers are missing from the cited chunks. On 106 claims built from number and name swaps, κ for supported vs not is 0.89 with the guard and 0.77 without, and no exact claim is downgraded. It still passes a name taken from elsewhere in the cited chunk and is not measured on paraphrased answers. Checking a sentence takes 94 ms p50 and 1.7 s p95 on those claims on an idle laptop, off the token path; the tail is the clause re-check of long claims first read as partial. Sources: `benchmarks/results/m22-verifier-human-raw.md`, `m22-verifier-human-adjudicated.md`, `m22-verifier-swaps.md`, `verifier-bakeoff-human-adjudicated.md`, `verifier-swap-guard-swaps.md`, `verifier-latency-idle.md`.
- **The benchmark questions are synthetic.** The 300 questions per corpus were written by an LLM and 10% of them reviewed by another LLM. On 60 learner-style questions that do not reuse the book's wording, recall@2k falls from 0.86 to 0.78. Questions and labels written by people are still to come.
- Context precision results in `benchmarks/results/` dated before 2026-11-14 use an older definition that could not separate configurations; see `docs/devlog/M2.md`.
- `lumen-lab score-external` is new, and its input format may change.

- **Standalone checking with an NLI model is slow on long passages.** `lumen verify` with `nli-deberta-v3-xsmall` checked 2.0 sentences per second on five-claim requests over 100 dev claims whose passages are whole sections, at 3.5 s p95 per answer and under 500 MB of memory; `lexical` checked 159 per second. One run on an idle laptop (`benchmarks/results/verify-baseline.md`). Shorter passages should be faster; that is not measured.
- **The `uncertain` margin rests on few rows.** It was fitted on 100 dev claims with one labeller, and the NLI value sits at the edge of the searched grid with 4 rows in its band (`benchmarks/results/verifier-margin.md`). It is exploratory.
- **The standalone checker reads English only, by a heuristic.** Unless `options.language` says otherwise, an answer is judged English by its words and script. Latin-script languages other than German, Spanish, French, Italian and Portuguese, such as Dutch, Swedish or Polish, can pass as English, and a mixed-language answer is judged as a whole. A one-digit swap such as 4 to 5 is caught only by the conflicting-number rule. A passage with no prose sentence of 12 or more characters gives no premise, so a sentence checked only against it is `unsupported`. There is no per-request timeout; the size limits bound the work.
- **Exact assurance missed its target.** On the pre-registered constructed set, 13 of 70 quotes released by `--assurance exact` were context errors (18.6%; one-sided 95% upper bound 27.9%) against a 1% target, and 13 of 100 errors were released. The set was written by AI agents and the human spot check is pending. On RAGTruth QA fit the natural half has only 3 labelled errors in 142 and cannot test the target; the preset releases 1.8% of fit sentences and no whole answer. Sources: `benchmarks/results/exact-context.md`, `exact-coverage.md`, `docs/claims-ledger.md` rows 29–33.

## Documents

- PDFs are read for their text layer. A scanned PDF is read only when `LUMEN_OCR_COMMAND` names an OCR tool installed separately; Lumen ships none. Tables or multi-column layouts can come out in an odd order (ADR 0013).
- Word files are read as `.docx` (paragraphs, headings and lists; each table cell comes out as its own paragraph, images and comments are left out, and tracked deletions are dropped). Older `.doc` files and other Office formats are not read.
- Files are capped at 1 MB each, PDFs and Word files at 32 MB, fetched pages at 5 MB. Skipped files are listed in the ingest report.

## Scale and deployment

- One user or team per server: API keys and rate limits, no accounts or per-collection permissions.
- Measured up to one million chunks (roughly 200,000 to 330,000 short documents) on a 5.8 GB laptop: p95 retrieval 163 ms, 428 MB of server memory, 8.5 GB on disk. That run used a fast hashing embedder of the same dimension as the default; with the default embedder on a CPU, embedding is the slow part of ingest ([Running and scaling](operations.md#scaling-out)).
- The default vector index is an exact scan, linear in the number of chunks: about 0.1 s per question at a million chunks, an estimated 0.5 s at five million. Past that, use Qdrant (`LUMEN_VECTOR_BACKEND=qdrant`).
- No published container image; `deploy/docker-compose.yml` builds one locally.
- Plain HTTP only; see [Security model](security.md).
