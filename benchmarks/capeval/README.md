# Capability evaluation harness

Checks the self-learning engine against its design (C1 to C20) and against free rivals (H-B to H-J). The rules are fixed in [the preregistration](../../docs/prereg/2026-12-16-capability-eval.md); the verdict format is in [the plan](../../docs/eval/capability-plan.md).

## Run on CI

`capeval-linux` runs every job under a 5,800 MB, 4 CPU cgroup.

- A pull request that touches the harness runs it in smoke mode: tiny inputs, one seed, synthetic text. Smoke numbers are not committed or quoted.
- The scored run is dispatched once on `main`:

```
gh workflow run capeval-linux.yml --ref main -f commit=<sha of main>
```

H-E can run alone ([addendum 6](../../docs/prereg/2026-12-21-capability-eval-addendum-6.md)), with the same steps and memory cap as in the full run. The other comparisons keep their committed files:

```
gh workflow run capeval-linux.yml --ref main -f commit=<sha of main> -f only=memory
```

H-E also writes `memory-items.json`, one flag per repeat and arm and no dataset text. `lumen_lab.capeval.h2h_memory.score(items)` recomputes the chosen GPTCache variant, the rates, the difference and the bootstrap draws from it.

`capped.sh` sets the cap. A run of Lumen or of a rival that loses a process to it is `not run (budget)` ([addendum 4](../../docs/prereg/2026-12-20-capability-eval-addendum-4.md)); the harness counts OOM kills in the scope's `memory.events`, and the `cap` job proves it with real kills.

## Peak memory without scores

`capeval-memory` shows whether a rival's shard fits the cap at full size, without a scored run. It starts on a push to a `capeval-memory/**` branch, or by hand:

```
benchmarks/capeval/capped.sh uv run --directory python --no-sync lumen-lab capeval memory-fit --shard hhem --lumen <lumen>
```

It runs the shard's own code on synthetic text that has the recorded length of every dev row, so it reads no dataset text. It discards the predictions, writes no result file and prints one `[memfit]` line: items done, peak memory, time and OOM kills. `peak_held_mib` leaves out the file cache, which the kernel gives back before it kills; `peak_with_file_cache_mib` is the cgroup's own peak and can touch the cap without a kill. The command fails unless every item is done with no kill.

[`lean.py`](lean.py) holds the two savings for rivals: HHEM's attention in blocks of rows, with its far position bias inside the query-key product, and SetFit's training pairs read from disk. [`lean_check.py`](lean_check.py) compares both with the original code on every pull request ([addendum 5](../../docs/prereg/2026-12-20-capability-eval-addendum-5.md)).

## Run locally

```
cargo build --release -p lumen-cli
cd python
uv run lumen-lab capeval rerank --smoke --lumen ../target/release/lumen --out <dir>
uv run lumen-lab capeval verdict --out <dir>
```

Jobs: `conformance`, `labels` (H-B), `calibration-drift` (H-C, H-D), `memory` (H-E), `rerank` (H-F), `adapter` (H-G, H-J), `redaction` (H-H), `recipe` (H-I), `verdict`.

`adapter` runs as shards ([addendum 2](../../docs/prereg/2026-12-17-capability-eval-addendum-2.md), B4): `--shard <name>` runs one of `lumen-head`, `lumen-bitfit`, `lumen-lora`, `shipped`, `hhem`, `minicheck-roberta`, `lettucedetect`, `alignscore`, `plain_lora`, `setfit` and writes `adapter-shard-<name>.json`; `--combine` turns the shard files into `adapter.json` and `adapter-export.json`. Without either flag the job runs every shard in turn, then combines.

Every job prints `[capeval <job>] stage=<stage> items=<done>/<total> stage_elapsed=… elapsed=…` at each stage change and every 60 seconds (`CAPEVAL_PROGRESS_SECONDS` sets the interval, 0 turns the periodic line off), and records each stage's wall time under `provenance.stage_seconds`.

`conformance` runs every check except C14 and C19, which run after the adapter and recipe jobs. `--checks` picks some and `--tag` names the file. Set `CAPEVAL_CARGO_PROFILE=debug` to run the Rust tests without a release build.

## Rivals

`lumen_lab` never imports a rival. Each group has its own environment with pinned requirements in [`requirements/`](requirements/), and [`worker.py`](worker.py) runs inside it. Point the harness at an interpreter:

| Variable | Requirements | Rivals |
| --- | --- | --- |
| `CAPEVAL_PY_CLASSIC` | `classic.txt` | Crowd-Kit, MAPIE, scikit-learn, NannyML, GPTCache, LightGBM, Presidio, Optuna; also reads the dev text |
| `CAPEVAL_PY_FINETUNE` | `finetune.txt` | plain PEFT LoRA, SetFit |
| `CAPEVAL_PY_LETTUCE` | `lettuce.txt` | LettuceDetect |
| `CAPEVAL_PY_ALIGN` | `align.txt` (Python 3.10) | AlignScore |
| `CAPEVAL_PY_CHECKERS` | `../aggrefact/requirements.txt` | HHEM-2.1-Open, MiniCheck |

The redaction job also needs `requirements/harness.txt` (Faker) in the harness environment. A missing interpreter records the rival as `not run (install)`; it is never replaced.

Versions, licences and scan verdicts are in [LICENSES.md](LICENSES.md).

## The adapter comparison

Changes to the fixed rules are in `docs/prereg/2026-12-17-capability-eval-addendum-1.md`: C14 follows the design's fp32 fallback, and the floors of H-G and H-J are the swaps and human sets only. A scored run takes both floor sets whole and stops otherwise; the 10-row sets are smoke only.

H-G and H-J need a checked rehearsal pack and a Fisher file, in `CAPEVAL_REHEARSAL_PACK` and `CAPEVAL_FISHER`; the `adapter` job builds both. Without them a scored run records both as `not run (not built)`, and C14 cannot check the quantised export.

## Data

Dev splits only. `memory` and `adapter` read the gated AggreFact dev text with `HF_TOKEN`, append a line to `benchmarks/aggrefact/reads.jsonl`, copy it into the results, and fail if a dataset row appears in any result file. Commit the ledger lines with the results.
