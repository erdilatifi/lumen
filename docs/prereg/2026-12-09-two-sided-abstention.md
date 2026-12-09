# Two-sided abstention and the risk-coverage report

Fixed on 2026-12-09, before any unsupported-side signal of this stage was scored. Builds on `2026-12-08-grounding-s6-abstention.md`, whose unsupported side never decided.

## Data

LLM-AggreFact dev, `--max-per-subset 1000 --seed 0`: the stage 5 probe shards (signals of stages 1 to 4) joined by subset and claim index with the product run that carries the shipped combiner's `probability` (run 2 of `2026-12-09-ship-combiner.md`). dev-A is 60% of each subset (seed 0), dev-B the rest, as in stage 6. dev-B was already read by stage 6, so the held-out figures here are not independent of that stage; no test split is read.

## Signals

Supported side, each ranks claims by how likely they are supported:

- `p`: the product's combined probability (minimum over sentences);
- `score`: the product score;
- `atom_score`, `cover_score`, `mean_sentence`.

Unsupported side, each ranks claims by how likely they are unsupported:

- `1 - p`, `1 - score`, `1 - atom_score`, `novel_mass`;
- `guards`: the claim is flagged if a typed guard fired (`number_mismatch`, `negation_mismatch`, `entity_mismatch`, `unit_mismatch`, `date_mismatch`, `version_mismatch`, `identifier_mismatch` in any sentence's reasons) or `novel_number` or `novel_name` is set; flagged claims rank first, then by `1 - p`;
- `full`: one minus the raw output of the stage 5 model refitted on dev-A with every stage 5 input (the information gate of stage 5 chooses which enter; atoms, absence and the guard flags among them).

## Threshold and choice

For one side and signal: claims sorted by the signal, a prefix grows by 25 claims from 100, and a prefix passes at precision level π if the one-sided Clopper-Pearson upper bound (delta 0.05) of its error rate on dev-A is at most 1 - π; the sequence stops at the first failure and the last passing prefix gives the threshold. Per side and per π in {0.90, 0.95, 0.98}, the signal chosen is the one whose threshold decides the most dev-A claims. The chosen threshold is then applied unchanged to dev-B.

Overall: a claim is decided supported if the supported side decides it and the unsupported side does not, and the other way round; a claim both sides decide is undecided.

## Decision

- A side is certified at π if, on dev-B, the one-sided Clopper-Pearson lower bound (delta 0.05) of the precision on its decided claims is at least π and it decides at least 1% of dev-B claims. Otherwise the side does not decide at π and its certified coverage is reported as 0.
- Reported per side and overall, at each π: dev-A coverage, dev-B coverage with a 95% Clopper-Pearson interval, dev-B precision with a 95% interval, and, as description only, the all-dev point frontier (largest prefix with point precision at least π).
- The two-sided change is kept if, at π = 0.95, overall dev-B coverage exceeds the supported-side coverage alone and the overall dev-B lower bound is at least 0.95. Otherwise it is recorded as not met and the unsupported side stays off by default.
- Nothing here ships a threshold as a product default. The fitted thresholds are written to `benchmarks/results/` only.

## Report

`benchmarks/aggrefact/risk_coverage.py` writes `benchmarks/results/aggrefact-2026-12-09-risk-coverage.md` and `.json`: per side and overall, coverage at 90, 95 and 98% precision with the intervals above, and the full risk-coverage curve (coverage against error for every prefix) as JSON.
