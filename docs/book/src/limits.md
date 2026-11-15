# Limits

What Lumen does not do yet, and where its numbers are weaker than they look. The sources named here are in the repository.

## Measurement

- **Abstention costs coverage.** With a 5% risk target, the calibrated rule answers 27.9% of questions on the Rust Book and Reference (risk 4.3%) and 14.6% on the rmcp code base (risk 4.0%). At about 70% coverage the risk is 15.0% and 18.5%. The labels are synthetic questions scored by retrieval (recall ≥ 0.5 counts as good); no answer was judged by a person. Sources: `benchmarks/results/*-a3-context-calibration.json`, `docs/devlog/M4.md`.
- **The verifier is not measured against people.** `nli-deberta-v3-xsmall` reaches κ 0.70 [0.58, 0.81] over three classes on 100 claims labelled by construction, and κ 0.68 [0.56, 0.80] on a blind second labelling by an LLM. It catches only 7% of swapped claims. A swap guard downgrades a supported claim whose numbers are missing from its premise sentences or whose names and identifiers are missing from the cited chunks. On 106 claims built from number and name swaps it lifts κ for supported vs not from 0.76 [0.62, 0.89] to 0.86 [0.74, 0.96] and cuts the swaps passed as supported from 9 of 76 to 4, with no false downgrades on 30 exact claims. It still passes a name taken from elsewhere in the cited chunk, it is not measured on paraphrased answers, and it changes nothing on common-word swaps. Checking a sentence takes 191 ms p50 and 707 ms p95, off the token path. Sources: `benchmarks/results/verifier-bakeoff-construction.md`, `verifier-bakeoff-llm.md`, `verifier-swap-guard-swaps.md`, `verifier-swap-guard-construction.md`.
- **The benchmark questions are synthetic.** The 300 questions per corpus were written by an LLM and 10% of them reviewed by another LLM. On 60 learner-style questions that do not reuse the book's wording, recall@2k falls from 0.86 to 0.78. Questions and labels written by people are still to come.
- Context precision results in `benchmarks/results/` dated before 2026-11-14 use an older definition that could not separate configurations; see `docs/devlog/M2.md`.
- `lumen-lab score-external` is new, and its input format may change.

## Documents

- PDFs are read for their text layer only. Scanned pages need OCR first, and tables or multi-column layouts can come out in an odd order (ADR 0013).
- Word and other Office files are not read.
- Files are capped at 1 MB each, PDFs at 32 MB, fetched pages at 5 MB.

## Scale and deployment

- One user or team per server: API keys and rate limits, no accounts or per-collection permissions.
- Not tuned for millions of documents. The default vector index is exact search in SQLite; `docs/scaling.md` describes what would change, and Qdrant is available behind `LUMEN_VECTOR_BACKEND=qdrant`.
- No published container image; `deploy/docker-compose.yml` builds one locally.
- Plain HTTP only; see [Security model](security.md).
