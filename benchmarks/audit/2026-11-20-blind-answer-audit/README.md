# Blind answer audit, 2026-11-20

Protocol: `docs/prereg/2026-11-20-blind-answer-audit.md`. Generated at commit 391b0eb by `lumen-lab audit-sheets`; file hashes are in `manifest.json`.

| File | For |
| --- | --- |
| `sheet-r1.md`, `labels-r1.csv` | reviewer 1 only |
| `sheet-r2.md`, `labels-r2.csv` | reviewer 2 only |
| `practice.md`, `practice-labels.csv` | both, before the census; not analysed |
| `key.json` | nobody until both label files are complete |

## Reviewers

1. Label the 5 practice items, then compare notes on the rubric with the other reviewer.
2. Label all 286 items of your own sheet in your own labels file: `correct` is `correct`, `partial` or `wrong`; `supported` is `yes`, `partly` or `no`; `note` is optional.
3. Do not open `key.json`, `python/runs/` or `benchmarks/labels/`, and do not discuss items, until both files are complete.

A labels file can also be filled in a local browser page that shows one item at a time and writes each label to the CSV as it is saved. From `python/`:

```
uv run python -m lumen_lab.labelpage --sheet ../benchmarks/audit/2026-11-20-blind-answer-audit/sheet-r1.md --labels ../benchmarks/audit/2026-11-20-blind-answer-audit/labels-r1.csv
```

It opens `http://127.0.0.1:7790/` at the first unlabelled item. Number keys pick an option for the marked field, Enter saves and moves on, and the arrow keys move without saving. The page refuses `key.json` and accepts only values from the rubric.

## Owner

From `python/`:

```
uv run lumen-lab audit-analyse --dir ../benchmarks/audit/2026-11-20-blind-answer-audit --name m23-human-audit
```

prints raw κ and writes `adjudication.csv`. Fill in `label`, `decided_by` and `reason` for every row, then:

```
uv run lumen-lab audit-analyse --dir ../benchmarks/audit/2026-11-20-blind-answer-audit \
  --adjudication ../benchmarks/audit/2026-11-20-blind-answer-audit/adjudication.csv \
  --name m23-human-audit
```

writes `benchmarks/results/m23-human-audit.md`.

## Note (2026-11-22)

The sheets show each answer's full draft, not the text Lumen shows a reader. In strict mode the shown text keeps only the sentences the verifier marked supported. Labels made on these sheets measure draft correctness. Before anyone labels, the owner decides whether to label them as they are or to regenerate them from a new hosted run, which would show the shown text. The sheet tool now refuses to overwrite a labels file that holds any label.
