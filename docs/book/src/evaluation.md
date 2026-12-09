# Scoring retrieval

## Metrics

| Metric | What it measures |
| --- | --- |
| Recall at a budget | share of the gold evidence characters covered by the passages that fit the token budget |
| Context precision | rank-aware: the mean, over packed passages that contain gold evidence, of the precision at that passage's rank; rewards evidence placed above noise |
| MRR | reciprocal rank of the first passage with gold evidence |
| nDCG@10 | discounted gain over the first ten passages, where a passage's gain is the share of gold evidence it covers for the first time |

Every metric is reported with a bootstrap 95% interval. Comparisons between two runs are paired by question.

## Scoring another system

`lumen-lab score-external` scores results that Lumen did not produce. The input is one JSON line per question, with passages in rank order:

```
{"id": "deploy-train", "passages": [
  {"text": "passage text"},
  {"document": "docs/backups.md", "text": "passage text"},
  {"document": "docs/backups.md", "start": 120, "end": 310}
]}
```

- `id` is the case id from the eval set; `question` with the exact question text also works.
- `text` is located in the documents, first as an exact match and then ignoring whitespace differences. `document` narrows the search and matches a document id, its URI, or the end of its URI.
- `start` and `end` are code-point offsets into the text as Lumen stored it.
- Passages that cannot be located still use budget but count as no evidence; the report says how many there were.
- The format is frozen at version 1.0, with an optional `"version": "1.0"` field on each line. The JSON Schema and the versioning policy are in [`docs/score-external-format.md`](https://github.com/erdilatifi/lumen/blob/main/docs/score-external-format.md). A malformed file stops with a message naming the line and field.

```
uv run lumen-lab score-external results.jsonl --bundle my-set.json \
  --baseline baseline.jsonl --budget 2000 --rows rows.jsonl
```

## Your own eval set

1. Ingest your documents: `lumen ingest ./docs --collection docs`.
2. Build an eval set with `uv run lumen-lab testset`, or promote real questions from traces with `lumen lab promote <trace id> --eval-set my-set`.
3. Review and fix gold spans in the web app under **Lab → Test sets**.
   An unanswerable question is written from one passage, so another document may still answer it. With `--provider`, `testset` checks each one against the closest passages in the whole corpus and drops those it finds answered. For older sets, `uv run lumen-lab audit-unanswerable` runs the same check and records the verdicts, and `stage2-report --audit` reports with and without the relabelled questions.
   The judge in `stage2` sees the question, the reference and the gold evidence, so it can mark a true detail that the reference leaves out as wrong. Check its "incorrect" verdicts against the source, record the ones it got wrong in a JSONL file (`run`, `case_id`, `eval_set`, `verdict`, `note`) and pass it to `stage2-report --judge-audit`; `benchmarks/labels/judge-audit.jsonl` is the file for the bundled sets. `stage2 --rejudge` judges every answer again after a change to the judge.
   A judge, and a review by the assistant that ran the evaluation, are model raters. For a human number, `uv run lumen-lab audit-sheets` writes blind sheets of every shown answer for two reviewers, and `audit-analyse` reports their agreement, the disagreements to adjudicate, and the answer measures on the adjudicated labels. `docs/prereg/2026-11-20-blind-answer-audit.md` is the protocol used for the bundled sets.
4. Export a bundle once: `uv run lumen-lab export-eval-set --collection docs --eval-set my-set --out my-set.json`. The bundle stores each document's text, revision and content hash.
5. Run your pipeline on the bundle's questions and score it as above.

## The quality gate

`.github/workflows/eval-gate.yml` runs on pull requests. It scores a fixed, seeded template test set over the pinned Rust Book and compares recall@2k per question with `benchmarks/gate/baseline.json`, using a paired bootstrap with 10,000 resamples. It fails when the branch is probably worse (P(not worse) < 0.05), when mean recall drops by more than 3 points, or when more than 10% of the baseline questions are missing (ADR 0011). A pull request that changes retrieval on purpose regenerates the baseline with `lumen-lab gate --update`, so the change is visible in its diff.

## Reference data: RAGTruth QA

The verifier is measured against labels written by people outside the project. `lumen-lab reference-*` imports the QA task of RAGTruth (Niu et al., ACL 2024): 5,934 answers to 984 question groups, with hallucinated spans marked by human annotators. The labels are never edited. The passages come from MS MARCO, whose terms allow non-commercial research use, so thresholds fitted on these labels are not shipped until that is decided.

The data is split once into three parts by question group, so no question, and no passage, appears in two parts:

- **fit**: 264 groups, read freely for analysis and model selection.
- **calibration**: 360 groups, read once in total, only through a committed pre-registration that fixes the method before the read.
- **lock**: 360 groups, read once, at the Phase 8 milestone, through a pre-registration that names it and fixes every threshold.

The sizes follow the floor rule for the `certified` level: 72 independent answers give a 95% upper bound under 5% with no error, and the plan assumes a fifth of answers are released. One response per group is the primary, so the bound counts independent units.

The split cannot be chosen after the fact. The pre-registration commits the hash of a secret, the hash of the code that freezes the split and a future round of the drand public randomness beacon. The salt is the hash of the secret and that round's randomness, which nobody knew when the commitment was made. `reference-check` re-derives the split from the salt, and `reference-audit` re-derives the salt from the beacon. With `--beacon` it fetches that round from drand, checks that it matches the manifest and verifies its BLS signature against the default chain's public key, so a made-up round fails.

Every read goes through `reference-export` and is written to `benchmarks/reference/ragtruth-qa.reads.jsonl`, a hash-chained log. CI runs `reference-audit --against <freeze commit>`, so a rewritten log, a held-out read without a preregistration, a second calibration or lock read, or a lock read outside its milestone fails the build. Until the calibration milestone, CI also passed `--no-heldout`, which fails on any held-out read; the spec drops it once that milestone is reached, and the preregistered calibration and lock reads of 2026-11-29 reached it. The guard is procedural: the raw files are on disk, and a deleted uncommitted tail of the log cannot be detected.

To reproduce the fit baseline:

```
uv run lumen-lab reference-fetch
uv run lumen-lab reference-export --split fit --purpose "fit baseline" --out runs/ragtruth-fit.jsonl
lumen verify runs/ragtruth-fit.requests.jsonl --out runs/ragtruth-fit-nli.jsonl
uv run lumen-lab reference-baseline --records runs/ragtruth-fit.jsonl --reports nli=runs/ragtruth-fit-nli.jsonl --out ../benchmarks/results/ragtruth-fit-baseline
```

Every fit number is exploratory and descriptive: it is computed on the split it describes. An answer AUROC is always shown with the length controls beside it, because longer RAGTruth answers are more often hallucinated.

### Fit baseline, M32

On the 1,590 fit answers, 27.2% contain a hallucinated span and 8.3% of sentences are unsupported. The full tables are in `benchmarks/results/ragtruth-fit-baseline.md`; 95% intervals are cluster-bootstrap intervals over question groups.

| | NLI (`nli-deberta-v3-xsmall`) | `lexical` |
| --- | --- | --- |
| Sentence AUROC | 0.764 [0.738, 0.788] | 0.747 [0.721, 0.773] |
| Answer AUROC | 0.694 [0.664, 0.723] | 0.654 [0.624, 0.682] |
| Answer AUROC within generating model | 0.623 [0.588, 0.657] | 0.560 [0.527, 0.594] |
| Released with a `supported` sentence: coverage | 0.718 [0.687, 0.750] | 0.461 [0.422, 0.498] |
| Released with a `supported` sentence: risk | 0.025 [0.014, 0.036] | 0.020 [0.009, 0.034] |

Answer length alone, by characters, ranks hallucinated answers at AUROC 0.700 [0.668, 0.731], level with the NLI answer score. Part of what the answer score sees is that long answers are more often wrong. Within one generating model it falls to 0.623, so part also comes from which model wrote the answer. The sentence score is the better guide to what the verifier checks. No fit threshold reaches 1% risk.

The NLI run took 9.6 hours on the laptop, 0.3 sentences per second, because RAGTruth passages are long. This was measured before the M54 speed change; after it the same sentences took 1,619.6 s, 7.0 per second, on a GitHub runner, with sentence AUROC 0.765 [0.739, 0.789] and answer AUROC 0.696 [0.666, 0.726] (`benchmarks/results/m54-ragtruth-fit.md`). After M57 (margin 0.05, whole-document reading) they took 3,636.7 s, 3.1 per second, with sentence AUROC 0.758 [0.729, 0.785] and answer AUROC 0.686 [0.654, 0.715]; answers released with a `supported` sentence rise from 0.713 to 0.875 of all answers, and their risk from 0.023 to 0.074 [0.057, 0.092] (`benchmarks/results/m57-ragtruth-fit.md`). The lexical run took 19 seconds.

### Bake-off v2, M34

The pre-registered bake-off (`docs/prereg/2026-11-23-better-signals.md`, sections 5 to 7) compared three backends on a registered sample of the fit split: 198 answers in 33 question groups, 1,265 sentences, 94 of them unsupported. Labels are the RAGTruth annotators'. Intervals are cluster-bootstrap intervals over question groups, 2,000 resamples. The full report is `benchmarks/bakeoff-v2/report.md`.

| Backend | Sentence AUROC | AURC | With guards | Gain over xsmall |
| --- | --- | --- | --- | --- |
| `nli-deberta-v3-xsmall` | 0.720 [0.679, 0.768] | 0.031 [0.018, 0.048] | 0.718 [0.677, 0.766] | |
| `nli-deberta-v3-small` | 0.745 [0.699, 0.793] | 0.028 [0.015, 0.045] | 0.746 [0.701, 0.794] | 0.025 [-0.016, 0.071] |
| `lexical` | 0.708 [0.636, 0.766] | 0.032 [0.022, 0.045] | 0.711 [0.645, 0.766] | -0.012 [-0.097, 0.054] |

The sample and the scoring differ from M32, so these numbers are not comparable with the table above. With 33 groups the smallest AUROC gain the sample can detect is 0.075, so the 0.025 gain of `small` is inconclusive.

Cost on the laptop, CPU only, int8 ONNX: `xsmall` p50 3,275.8 ms, 1.8 sentences per second, 0.47 GB peak; `small` p50 5,635.0 ms, 1.0 sentences per second, 0.69 GB peak; `lexical` p50 10.4 ms, 505.6 sentences per second.

These backends were compared with batched scores, which depended on batch composition. A re-run after the M54 fix gives sentence AUROC 0.722 [0.682, 0.767] for `xsmall` and 0.747 [0.704, 0.792] for `small`, with the same decision (`benchmarks/results/m54-accuracy.json`). After M57: 0.733 [0.694, 0.777] and 0.755 [0.714, 0.799], the gain still inconclusive (`benchmarks/results/m57-accuracy.json`).

The typed guards fired on 5 of 1,163 human-supported sentences (0.43% [0.18, 1.00]) with either NLI backend, inside the 2% limit.

`small` passes the cost limits of the default-backend rule but would replace the default only if the lower bound of its gain were above 0. It is -0.016, so `nli-deberta-v3-xsmall` stays the default. A monotone combiner of the NLI and lexical scores, fitted out of fold by question group, reached 0.704 [0.659, 0.753], below `xsmall` with guards; it is exploratory and not used.

## Confirm-tier read of the shipped default, M56

`benchmarks/relevance/confirm.ps1` read the confirm tier of `rust-synth-300` and `rmcp-synth-300` once each with `default.yaml`; the reads are in `benchmarks/splits/*.reads.jsonl`, and a second read by the same candidate is refused. Results: `benchmarks/results/m56-confirm-rust.md` and `benchmarks/results/m56-confirm-rmcp.md`, with a reproducibility record beside each.
