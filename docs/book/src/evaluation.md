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
