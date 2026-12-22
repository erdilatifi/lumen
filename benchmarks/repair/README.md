# Repair study

Protocol: [preregistration](../../docs/prereg/2026-12-22-repair.md) and
[addendum 1](../../docs/prereg/2026-12-22-repair-addendum-1.md).

| File | Content |
| --- | --- |
| `power.py`, `power.md` | Sample size behind the preregistration |
| `coverage.py`, `coverage.md` | How often the intervals hold the truth on clustered questions |
| `corpora.yaml` | The pinned Cargo book, uv documentation and Kubernetes concepts |
| `NOTICE.md` | Sources and licences of the generated questions |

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

It needs a server that holds the eval sets (a `reader` key in `LUMEN_KEY` is enough), exports only the dev cases of the three sets (295), and logs each
read in `benchmarks/splits/`. The file holds question texts written for this project, no document text, and is
committed with the other question files.

## Question files

`questions.py` writes the practice set (200), set N (2,000) and set O (45) once, with the writer model and seed
20261222, and refuses to overwrite a file. A new question is compared with the known questions, the practice set
and every earlier collection (near-duplicates at 0.6). A collection that yields too few is filled from the
others. Set O keeps a question only if a word of five letters or more from it occurs in its Kubernetes page and
in no document of the target collection, and the writer's reply to the answer check has `answered` exactly
`false`. `questions-manifest.json` holds counts, dropped numbers and file hashes. `lumen-lab testset` takes the
same filter as `--avoid FILE...` and a `--seed`.

## Workflow

`repair-linux` (`.github/workflows/repair-linux.yml`) is started by hand.

| Mode | What it does |
| --- | --- |
| `questions` | Writes the question files and uploads them; needs `questions-k.jsonl` committed |
| `practice` | 20 shards over the practice set, then headroom, share repaired, time per question, `verdicts_differ` and `draft_cut` |
| `scored` | 20 shards over K, N and O, injection cases, judge, blind sheet, controlled set, judge error, result hashes; a separate job collects and judges the P-B13 rewrites |

`guard.py` refuses `practice` and `scored` unless the run starts from `main`, `frozen.json` exists, the addendum
it names holds the commit and every hash, the question files and the workflow file match the frozen commit, and
there are at least 150 practice questions. `scored` also needs the owner's yes, the experiment-memory check, and
`practice.json` of a valid practice run on the same commit that did not stop and saw no differing verdicts.
`frozen.json` is `{"commit", "addendum", "workflow_sha256", "files": {path: sha256}}`, committed with the
addendum. `practice.json` is the practice run's artifact, committed with its result addendum.

A shard that fails is repeated with "Re-run failed jobs": it downloads its stored replies and continues.

Artifacts of a run hold replies and passages of the public corpora, and can be downloaded by others. For the
blind labelling, download `sheet` alone. `sheet-key` shows which arm each item came from: add its `key.json` to
the sheet folder only after every item is labelled.

## RAGTruth responses for the rewrite sample

`ragtruth.py` reads ids, tasks and splits first and builds the list of allowed responses; only then does it
read text, for allowed responses alone. It raises and stops the run when a reserved, test or unlisted response
reaches it. Grouping reads the question and passages of sources that have a `fit` response, and no others.

`pb13.py` collects the 200 rewrites with the server and judges them:

```
uv run python -m lumen_lab.repair.pb13 run --binary LUMEN --models MODELS --generator-url URL --generator NAME --work WORK
python -m lumen_lab.repair.judge score --cache CACHE --inputs WORK/pb13-judge.jsonl --out scores.jsonl \
    --failures failures.jsonl
uv run python -m lumen_lab.repair.pb13 report --work WORK --scores scores.jsonl --out pb13.json
```

A response is checked first against its whole source through `/v1/verify`. For each response with an unsupported
sentence, the source is indexed as its own collection and the response is replayed as the draft, so that the server
checks and rewrites it. A re-run with the same `--work` keeps what was already checked and rewritten.

## File formats

| File | One row or entry |
| --- | --- |
| Questions (JSON lines) | `{"id", "collection", "set": "K" / "N" / "O" / "P", "kind", "question"}`; written sets add `sources` |
| Scores (JSON lines) | `{"id": "question\|arm\|sentence", "score"}` |
| Judge failures (JSON lines) | `{"question", "step", "reason"}` |
| Injection (JSON) | `{"quote" / "both" / "rewrite": {"cases", "failed"}}` |

## Readings where the protocol leaves a choice

Each takes the side that cannot help the repair arms.

- A sentence released by `drop` without a citation is judged against every retrieved passage. A repaired sentence
  without a citation has no passage and counts as unsupported.
- The judge also scores the sentences `drop` removed, which the `loose` reference needs. They decide nothing.
- A bootstrap draw that leaves a figure undefined takes the worst value of that figure.
- A RAGTruth response cites nothing, and the server rewrites only a sentence that cites a passage. In the P-B13
  sample every sentence of the replayed draft cites all passages retrieved for its source.
- The P-B13 sample holds only rewrites the server makes: none in an answer it abstains from, none past the eighth
  failed sentence of an answer, and none after the 60,000 ms budget. These are counted and reported.
- For Summary and Data2txt the request switches the off-topic filter off, because their question is a fixed
  instruction.
