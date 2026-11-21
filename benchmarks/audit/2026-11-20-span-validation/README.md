# Gold span validation, 2026-11-20

Protocol: `docs/prereg/2026-11-20-span-validation.md`. Generated at commit 7a01291 by `lumen-lab span-sheets` from `.lumen/lumen.db` opened read-only; file hashes are in `manifest.json`.

150 answerable cases, 50 per eval set, stratified by kind with seed 7:

| Eval set | Part read | Population (factual / paraphrased / multi-hop) | Sample |
| --- | --- | --- | --- |
| `rust-template-300` | `train` and `dev` splits | 219 / 0 / 0 | 50 / 0 / 0 |
| `rust-synth-300` | dev tier of `rust-synth-300-g1` | 30 / 24 / 8 | 24 / 19 / 7 |
| `rmcp-synth-300` | dev tier of `rmcp-synth-300-g4` | 83 / 66 / 50 | 21 / 17 / 12 |

5 practice items come from unsampled cases of the same populations. One dev-tier access per split was logged under the name `span-validation` in `benchmarks/splits/*.reads.jsonl`; no confirm or sealed tier and no `test` split was read.

| File | For |
| --- | --- |
| `sheet-r1.md`, `labels-r1.csv` | reviewer 1 only |
| `sheet-r2.md`, `labels-r2.csv` | reviewer 2 only (same items, another order) |
| `practice.md`, `practice-labels.csv` | both, before the main sheet; not analysed |
| `key.json` | nobody until both label files are complete |

## Reviewers

1. Label the 5 practice items, then compare notes on the rubric with the other reviewer.
2. Label all 150 items of your own sheet in your own labels file: `contains` is `yes`, `partly` or `no`; `ambiguous` is `no`, `possibly` or `yes`; `note` is optional, and holds the other path when `ambiguous` is `yes`.
3. Each item shows the question and, for each gold span, its path, the span, and about 400 characters either side with the span between ⟦ and ⟧. Only the span counts. You may open and search the source corpus at the pinned revision.
4. Do not open `key.json`, `benchmarks/review/`, `docs/devlog/M2.md` or the eval-set exports, and do not discuss items, until both files are complete.

A labels file can also be filled in a local browser page that shows one item at a time and accepts only values from the rubric. From `python/`:

```
uv run python -m lumen_lab.labelpage --sheet ../benchmarks/audit/2026-11-20-span-validation/sheet-r1.md --labels ../benchmarks/audit/2026-11-20-span-validation/labels-r1.csv
```

If one person labels both roles (deviation in the pre-registration): do the reviewer 2 pass at least 7 days after finishing reviewer 1, on `sheet-r2.md` and a blank `labels-r2.csv`, without opening `labels-r1.csv`.

## Owner

From `python/`:

```
uv run lumen-lab span-analyse --dir ../benchmarks/audit/2026-11-20-span-validation --name span-validation
```

prints raw κ and writes `adjudication.csv`. Fill in `label`, `decided_by` (`discussion`, `third`, `self` or `stricter`) and `reason` for every row, then:

```
uv run lumen-lab span-analyse --dir ../benchmarks/audit/2026-11-20-span-validation \
  --adjudication ../benchmarks/audit/2026-11-20-span-validation/adjudication.csv \
  --name span-validation
```

writes `benchmarks/results/span-validation.md`. Add `--one-labeller` when both label files are one person's two passes; the report then calls κ self-agreement and tags every number that way.
