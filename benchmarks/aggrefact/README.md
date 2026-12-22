# LLM-AggreFact harness

Scores Lumen and reference checkers on LLM-AggreFact through the `aggrefact` workflow (`.github/workflows/aggrefact.yml`). Dataset text is CC BY-ND and is never committed; shards hold scores and verdicts only.

## Refit the product combiner on a new verifier backend

The product combiner (`crates/lumen-verify/src/combine.rs`) reads one weights file per backend id from `crates/lumen-verify/data/`. A backend with no file is unchanged. When a new NLI backend ships (for example the stage 8 model), refit in three steps. Fit and choose on dev only; the test split is read once, for the final sealed evaluation.

1. Run the product on dev with the signals emitted and no weights for the new backend:

```powershell
gh workflow run aggrefact.yml --ref <branch> -f split=dev -f max_per_subset=1000 -f seed=0 -f 'systems=["lumen@<commit>"]'
```

2. Download the shards of that run into `benchmarks/results/<name>-shards/`, then fit, write the weights file and the leave-one-subset-out report in one command (it refuses to write the file if the keep rule of `docs/prereg/2026-12-09-ship-combiner.md` is not met):

```powershell
python benchmarks/aggrefact/ship.py fit --shards benchmarks/results/<name>-shards --system lumen@<commit> --backend <backend id> --out benchmarks/results/<name>-combiner --model-out crates/lumen-verify/data/combiner-<backend id>.json
```

3. Register the file in `SOURCES` of `combine.rs`, rebuild, run dev again, and check parity:

```powershell
python benchmarks/aggrefact/ship.py parity --before benchmarks/results/<name>-shards --after benchmarks/results/<name>-after-shards --system lumen@<commit> --model crates/lumen-verify/data/combiner-<backend id>.json --out benchmarks/results/<name>-parity
```

The two-sided thresholds and risk-coverage curves are refit with `risk_coverage.py` on the same shards (`--product-shards` for the run that carries the combiner).

## Compare premises, sentence rules, calibration, cascade and judge on a trained backend

Each script has `--help`. All fit on dev-A and measure on dev-B (dev-A is 60% of each subset, seed 0), and none passes a floor that was not measured.

| Script | What it does |
| --- | --- |
| `premises.py run`, `floors`, `judge` | scores premise-selection variants, the swaps and human-label claims, and applies the keep rule |
| `sentence_rules.py` | rules over a claim's sentences, replayed from recorded sentence scores |
| `calibrate_tier.py margin`, `combine` | the margin grid under the 0.05 RAGTruth risk cap, and a refit of the shipped combiner (`ship.py`) on shards that carry its signals |
| `ragtruth_risk.py requests`, `measure` | RAGTruth fit release risk of the product's own verdicts, a premise variant, sentence rule, cascade or combiner |
| `cascade_band.py` | the fast-tier score band that sends sentences to the accurate tier, one by one as the product does |
| `judge_tier.py ask`, `score` | a hosted judge for escalated claims; `ask` is a dry run unless `--live` and `--cap-usd` are given |
| `judge_measure.py plan`, `ask`, `report`, `examples` | the second look of a local judge model on dev-A for `docs/prereg/2026-12-22-remote-judge.md`: `ask` keeps verdicts, spans and hashes in a ledger and never dataset text, `report` picks the band and the cuts once every call is answered, `examples` tries the prompt on the made-up cases in `judge_examples.json`; the `judge` workflow runs it with `judge_server.sh` |

`premises.py` re-implements the Rust premise selection in Python and takes the product's own passage and claim sentences from the `splits` example (`cargo build --release -p lumen-verify --example splits`, then `--splits target/release/examples/splits`). The product's contradiction, word-swap, negation and typed guards run through the same example on the premises the variant read, so they are the product's own code; `--no-guards` switches them off. Scores still differ from the product's, so numbers from the Python side only rank variants: every keep decision and every reported figure comes from the product (`lumen@<ref>+<backend>`) on the same shards. `premises.py parity` compares the two, and `benchmarks/results/btm-b3-prechecks.md` has the measured difference for the shipped model. `ragtruth_risk.py` takes the records of a logged fit read and the product's reports over its requests, replaces each checkable sentence's verdict with the scorer's and counts release risk with the reference baseline's own functions. An accepting sentence rule shows every sentence of the answer; a variant rescores every sentence, and keeps an exactly quoted one at 1.0 as the product does. The `aggrefact` workflow runs `premises.py` on 4-core runners when its `premises` input names a backend (`split=dev`); P-B5 latency counts only from there. It calls none of the other scripts.
