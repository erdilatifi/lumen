# lumen verify baseline (Phase 2, spec §4.12, R13)

Label type: measured. One run per backend and file, on an idle machine, before any optimisation. Not repeated to look for a better figure.

## Setup

- Input: `benchmarks/verify-baseline/single.jsonl` (100 requests, one dev claim and its premise each) and `five.jsonl` (20 requests of five claims and five premises each), both written by `lumen-lab verify-input` from `benchmarks/labels/claims-human.jsonl`. Sentence splitting merges or splits some claims, so `five.jsonl` has 92 sentences, not 100.
- Command: `lumen verify <file> --out <reports>`, release build of the code committed in `62ec178`, every pair of a request scored in one batched `entailment_pairs` call. Models from a local cache; nothing was downloaded.
- Time and rates come from the one-line summary `lumen verify` prints on stderr: seconds spent checking after the model is loaded, sentences per second, and per-request p50 and p95. Peak RAM is the process's peak working set, sampled every 100 ms from outside.
- Machine: AMD Ryzen 7 5700U, 5,989 MB RAM with 1,650 MB free before the runs, CPU load 9%, no cargo, rustc or Docker running.

## Result

| Backend | File | Sentences | Time | Sentences/s | p50 per request | p95 per request | Peak RAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| lexical | single | 104 | 0.130 s | 799.7 | 0.8 ms | 2.8 ms | 13.3 MB |
| lexical | five | 92 | 0.578 s | 159.2 | 28.4 ms | 42.2 ms | 13.6 MB |
| nli-deberta-v3-xsmall (INT8) | single | 104 | 42.967 s | 2.4 | 69.3 ms | 1,864.1 ms | 488.7 MB |
| nli-deberta-v3-xsmall (INT8) | five | 92 | 46.956 s | 2.0 | 2,299.0 ms | 3,517.5 ms | 455.0 MB |
| nli-deberta-v3-xsmall-fp32 | single | 104 | 50.531 s | 2.1 | 91.4 ms | 2,587.1 ms | 679.6 MB |
| nli-deberta-v3-xsmall-fp32 | five | 92 | 62.636 s | 1.5 | 2,925.0 ms | 5,486.7 ms | 623.2 MB |

| Backend | File | Pairs batched | Pairs live | Pairs unused | Supported | Partial | Unsupported | Contradicted | Uncertain | Quoted |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| lexical | single | 560 | 0 | 163 | 48 | 14 | 11 | 30 | 1 | 18 |
| lexical | five | 555 | 0 | 130 | 40 | 17 | 9 | 25 | 1 | 15 |
| xsmall INT8 | single | 560 | 0 | 24 | 41 | 23 | 14 | 25 | 1 | 18 |
| xsmall INT8 | five | 555 | 0 | 44 | 38 | 20 | 12 | 21 | 1 | 15 |
| xsmall fp32 | single | 560 | 0 | 20 | 42 | 23 | 14 | 24 | 1 | 18 |
| xsmall fp32 | five | 555 | 0 | 44 | 38 | 20 | 13 | 20 | 1 | 15 |

The one `uncertain` sentence in each run is not checkable; no sentence fell inside the margin.

## Registered targets

- **T8, batch throughput.** The roadmap hoped for 20 sentences per second with `lite` and set a kill rule: below 12, T8 becomes the measured value plus 25%. The batched INT8 xsmall throughput on five-claim requests is 2.0 sentences per second, so T8 is registered as **2.5 sentences per second**, measured on `five.jsonl` with every pair of a request scored in one batched call.
- **T11, verification component.** Checking a five-claim answer (4.6 sentences per request on average) takes 3,517.5 ms at p95 with INT8 xsmall, against the hoped 1.5 s. It is registered as the measured **3.52 s p95**; the end-to-end figures belong to Phase 10.

## Reading

Correction, 2026-12-07: the first bullet is wrong. A sentence is not scored against every window of every passage; `crates/lumen-verify/src/claims.rs` scores the three passage sentences with the most word overlap, plus at most two windows when no overlap is strong.

- The NLI time is dominated by long premises: the dev premises are whole sections, and each sentence is scored against every window of every passage. Short passages, as a RAG system usually sends, will be faster; that is not measured here.
- Batching scores the recorded superset of pairs; 4–8% of NLI pairs and 23–29% of lexical pairs were scored and not read (`pairs_unused`).
- Batched and unbatched checks give the same verdicts on `single.jsonl` with INT8 xsmall: 0 of 104 sentences flip (`crates/lumen-cli/tests/verify_batching.rs`, run once, `#[ignore]` because it needs the model).
