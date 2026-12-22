# Repair study

Protocol: [preregistration](../../docs/prereg/2026-12-22-repair.md) and
[addendum 1](../../docs/prereg/2026-12-22-repair-addendum-1.md).

| File | Content |
| --- | --- |
| `power.py`, `power.md` | Sample size behind the preregistration |
| `coverage.py`, `coverage.md` | How often the intervals hold the truth on clustered questions |

Commands run from `python/`. Run outputs hold dataset text and stay outside git.

## Blind sheet

```
uv run python -m lumen_lab.repair.sheet --shards SHARD... --scores scores.jsonl \
    [--judge-failures failures.jsonl] --out SHEET
uv run python -m lumen_lab.labelpage --sheet SHEET/sheet.md --labels SHEET/labels.csv
```

The sheet holds 150 sentences released by `drop`, 150 repaired by `quote`, and at most 100 more repairs that finished
within 8,000 ms. Neither the sheet nor the export output shows where a sentence came from. `seal.json` fixes the
scores, sheet and key; an export is never replaced, and the import refuses a changed file or a blank item.

## Verdict

```
uv run python -m lumen_lab.repair.decide --shards SHARD... --questions QUESTIONS... --scores scores.jsonl \
    --injection injection.json (--sheet SHEET | --no-labels) --out result.json
```

`--no-labels` leaves both verdicts undecided and reports judge figures only.

## File formats

| File | One row or entry |
| --- | --- |
| Questions (JSON lines) | `{"id", "collection", "set": "K" / "N" / "O", "kind"}` |
| Scores (JSON lines) | `{"id": "question\|arm\|sentence", "score"}` |
| Judge failures (JSON lines) | `{"question", "step", "reason"}` |
| Injection (JSON) | `{"quote" / "both" / "rewrite": {"cases", "failed"}}` |

## Readings where the protocol leaves a choice

Each takes the side that cannot help the repair arms.

- A sentence released by `drop` without a citation is judged against every retrieved passage. A repaired sentence
  without a citation has no passage and counts as unsupported.
- The judge also scores the sentences `drop` removed, which the `loose` reference needs. They decide nothing.
- A bootstrap draw that leaves a figure undefined takes the worst value of that figure.
