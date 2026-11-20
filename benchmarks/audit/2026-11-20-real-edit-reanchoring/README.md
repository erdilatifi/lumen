# Re-anchoring audit, 2026-11-20

Protocol: `docs/prereg/2026-11-20-real-edit-reanchoring.md`. Generated at commit e2f4a38 by `lumen-lab revision-sheet` from the corpus with manifest SHA-256 `8ef76b74…`; file hashes are in `manifest.json`.

| File | For |
| --- | --- |
| `sheet.md` | both reviewers; 280 items (T3 200, T2 40, T1 40), in random order, with no stratum or method shown |
| `labels.csv` | reviewer 1, every item |
| `labels-r2.csv` | reviewer 2, the seeded fifth of items listed in it |
| `key.json` | nobody until both label files are complete |

## Reviewers

1. Read the instructions at the top of `sheet.md`. For each item, open the linked N+1 file when no lettered candidate is right.
2. Fill in your own labels file: `class` is `exact`, `moved`, `edited` or `deleted`; `accept` lists every correct letter, separated by spaces; `quote` is the N+1 text where the evidence now is when no letter is right and the class is not `deleted`; `note` is optional.
3. Do not open `key.json`, `data/revisions/` or `benchmarks/results/m24-*`, and do not discuss items, until both files are complete. The letters do not say which method produced a candidate.

The same browser page as the answer audit works here; from `python/`:

```
uv run python -m lumen_lab.labelpage --sheet ../benchmarks/audit/2026-11-20-real-edit-reanchoring/sheet.md --labels ../benchmarks/audit/2026-11-20-real-edit-reanchoring/labels.csv
```

Number keys pick the class, `accept` takes the letters as typed, and an item labelled `deleted` counts as done.

The 40 T1 items have a constructed answer; agreement with it is reported as a check on the labels, not used to correct them.

## Owner

The labels are scored against the exact method outputs the sheet was made from. They are kept here as `items.jsonl.gz`, because the diff-match-patch baseline stops at a 5 s timeout and so gives different outputs on a slower or busier machine. The corpus texts are not committed; rebuild them from `python/` (needs the pinned git histories under `data/corpora/.history/`) and restore the outputs:

```
uv run lumen-lab revisions
gzip -dc ../benchmarks/audit/2026-11-20-real-edit-reanchoring/items.jsonl.gz > ../data/revisions/items.jsonl
```

Check that `data/revisions/manifest.json` hashes to `8ef76b74…` (the snapshot texts are deterministic), then:

```
uv run lumen-lab revision-bench --labels ../benchmarks/audit/2026-11-20-real-edit-reanchoring --name m24-real-edit-reanchoring-human
```

writes `benchmarks/results/m24-real-edit-reanchoring-human.md` with T2 and T3, the population false-anchor rate against the pre-registered threshold, and κ between reviewers.
