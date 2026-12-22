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

## Injection cases and controlled set

Both need a built `lumen`, its models and a running generator, so they run in the study workflow. Replies and
sentences go to `--work`, outside git.

```
uv run python -m lumen_lab.repair.injection --binary LUMEN --models MODELS --generator-url URL --generator NAME \
    --work WORK --out injection.json
uv run python -m lumen_lab.repair.controlled run --shards SHARD... --questions QUESTIONS... --scores scores.jsonl \
    --data DATA --binary LUMEN --models MODELS --generator-url URL --generator NAME --work WORK
uv run python -m lumen_lab.repair.controlled report --work WORK --scores controlled-scores.jsonl --out controlled.json
```

- Every injection case is indexed as its own collection. The draft is scripted; the rewrite request goes to the
  generator, except in `reply-ignore`, `reply-as-an-ai` and `reply-system`.
- The controlled set's damaged sentences come from a Python copy of `lumen-server`'s mutators. A test fails when the
  Rust source changes. Citation tags are never damaged.
- `controlled run` writes `controlled-judge.jsonl`, one `{"id", "passages", "sentence"}` row for each judgement needed.
- A damaged sentence whose new token also occurs in its passages is kept and counted apart
  (`not_noticed_token_in_evidence`).

## Judge

`judge.py` runs MiniCheck-Flan-T5-Large with the official code at the pinned commit
(`requirements-judge.txt`). `fetch` downloads the pinned revision and checks the weights' SHA-256. `score`
checks them again and refuses to run unless `HF_HUB_OFFLINE=1`. A sentence is scored against the full text of
the passages it cites, with citation markers removed; above 0.5 it counts as accepted.

```
python -m lumen_lab.repair.judge fetch --cache CACHE
python -m lumen_lab.repair.judge inputs --shards SHARD... --out WORK/judge-inputs.jsonl
HF_HUB_OFFLINE=1 python -m lumen_lab.repair.judge score --cache CACHE --inputs WORK/judge-inputs.jsonl \
    --out WORK/scores.jsonl --failures WORK/judge-failures.jsonl
python -m lumen_lab.repair.judge_error sample --work WORK
HF_HUB_OFFLINE=1 python -m lumen_lab.repair.judge score --cache CACHE --inputs WORK/judge-error-inputs.jsonl \
    --out WORK/judge-error-scores.jsonl --failures WORK/judge-error-failures.jsonl
python -m lumen_lab.repair.judge_error report --work WORK --scores WORK/judge-error-scores.jsonl --out judge-error.json
```

`judge_error sample` reads AggreFact dev without the RAGTruth subset and adds a line to
`benchmarks/aggrefact/reads.jsonl`, so it is run only as part of the registered procedure.

## Known questions

```
uv run python -m lumen_lab.repair.known --url http://127.0.0.1:7878 --out ../benchmarks/repair/questions-k.jsonl
```

It needs a server that holds the eval sets, exports only the dev cases of the three sets (295), and logs each
read in `benchmarks/splits/`. The file holds question texts written for this project, no document text, and is
committed with the other question files.

## RAGTruth responses for the rewrite sample

`ragtruth.py` reads ids, tasks and splits first and builds the list of allowed responses; only then does it
read text, for allowed responses alone. It raises and stops the run when a reserved, test or unlisted response
reaches it. Grouping reads the question and passages of sources that have a `fit` response, and no others.

## File formats

| File | One row or entry |
| --- | --- |
| Questions (JSON lines) | `{"id", "collection", "set": "K" / "N" / "O", "kind", "question"}` |
| Scores (JSON lines) | `{"id": "question\|arm\|sentence", "score"}` |
| Judge failures (JSON lines) | `{"question", "step", "reason"}` |
| Injection (JSON) | `{"quote" / "both" / "rewrite": {"cases", "failed"}}` |

## Readings where the protocol leaves a choice

Each takes the side that cannot help the repair arms.

- A sentence released by `drop` without a citation is judged against every retrieved passage. A repaired sentence
  without a citation has no passage and counts as unsupported.
- The judge also scores the sentences `drop` removed, which the `loose` reference needs. They decide nothing.
- A bootstrap draw that leaves a figure undefined takes the worst value of that figure.
