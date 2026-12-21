# Drift and recipe suites, scored run

Preregistration: [2026-12-21-drift-recipe.md](../../../docs/prereg/2026-12-21-drift-recipe.md). GitHub Actions run 50831079518 at commit `a13306713977f504d93bb547dc2df647da3fdd62`, free runners, one scored read. All figures here are measured on constructed streams and surfaces in that run. They are not measurements on real traffic.

Files: `drift.json` (tuning choices, every cell, tallies, smallest detectable change), `recipe.json` (every run of every arm), `recorded-grid.json` (the 243 replayed recipes).

## Drift: Lumen monitor against tuned rivals

Each entry is win/tie/loss for Lumen over 16 changed cells at N labels (two base rates, two raised rates, four change kinds). A cell where an arm is over the false-alarm budget counts as neither and is shown after "over".

| Rival | N | Detection rate | Delay |
| --- | --- | --- | --- |
| CUSUM | 15 | 0/1/15 | 0/1/15 |
| CUSUM | 50 | 1/8/7 | 0/7/9 |
| CUSUM | 100 | 0/2/14 | 0/3/13 |
| CUSUM | 200 | 1/3/12 | 1/1/14 |
| CUSUM | 400 | 0/0/16 | 0/0/16 |
| Page-Hinkley | 15 | 0/2/14 | 0/2/14 |
| Page-Hinkley | 50 | 9/3/4 | 0/5/11 |
| Page-Hinkley | 100 | 10/4/2 | 14/2/0 |
| Page-Hinkley | 200 | 1/4/11 | 4/4/8 |
| Page-Hinkley | 400 | 1/0/15 | 2/0/14 |
| DDM | 15 | 16/0/0 | 16/0/0 |
| DDM | 50 | 8/0/0, over 8 | 8/0/0, over 8 |
| DDM | 100 | 7/1/0, over 8 | 5/2/1, over 8 |
| DDM | 200 | 8/0/0, over 8 | 7/1/0, over 8 |
| DDM | 400 | 8/0/0, over 8 | 6/2/0, over 8 |
| ADWIN | 15 | 16/0/0 | 16/0/0 |
| ADWIN | 50 | 16/0/0 | 16/0/0 |
| ADWIN | 100 | 16/0/0 | 16/0/0 |
| ADWIN | 200 | 8/2/6 | 12/2/2 |
| ADWIN | 400 | 4/2/10 | 6/4/6 |

Totals over all N, 80 changed cells per rival:

| Rival | Detection w/t/l (over) | Delay w/t/l (over) |
| --- | --- | --- |
| CUSUM | 2/14/64 (0) | 1/12/67 (0) |
| Page-Hinkley | 21/13/46 (0) | 20/13/47 (0) |
| DDM | 47/1/0 (32) | 42/5/1 (32) |
| ADWIN | 60/4/16 (0) | 66/6/8 (0) |

### Lifetime false alarms on unchanged streams (1,000 per cell)

| Arm | Lowest | Highest |
| --- | --- | --- |
| Lumen | 0.011 | 0.050 |
| CUSUM | 0.012 | 0.041 |
| Page-Hinkley | 0.009 | 0.056 |
| DDM | 0.000 | 0.225 |
| ADWIN | 0.000 | 0.063 |

DDM exceeds the 0.05 budget on unchanged streams in several cells because no setting in its grid met the budget in tuning there.

### Smallest detectable change

Smallest raised flagged rate (sudden change after the first third of the labels, steps of 0.05 up to 0.60) that the Lumen monitor detects in at least 90% of streams. Claims assume the default audit rate of 0.02 and a label for every audited claim (N / 0.02).

| Labels N | Claims | From base rate 0.05 | From base rate 0.10 |
| --- | --- | --- | --- |
| 15 | 750 | 0.55 | none up to 0.60 |
| 50 | 2,500 | 0.30 | 0.40 |
| 100 | 5,000 | 0.20 | 0.35 |
| 200 | 10,000 | 0.20 | 0.30 |
| 400 | 20,000 | 0.15 | 0.30 |

## Recipe search

Mean regret (lower is better) over 30 seeds after 5, 10, 20 and 40 evaluations, and mean constraint violations. "Lumen" is `recipe.search` with its holdout guard.

### Recorded surface

Invalid under the preregistered rule: recorded: the start is already at the optimum. All 243 recorded recipes gave the same stream objective, 0.00319, so there is no headroom to search and no arm was scored. This suite therefore says nothing about recipe search on the recorded data. The sim-holdout objective is constant too (0.00316 for every recipe). This matches the committed finding on the same shards and learner in [`../recipe/README.md`](../recipe/README.md) (run 49906284941, `headroom.json`): every H8 cell met its target before any label, because the `l1` arm has no headroom there. This run did not measure that cause again; a recorded surface with headroom needs other shards or another learner.

### Noisy surface

Regret at the start: 1.464.

| Arm | 5 | 10 | 20 | 40 | Violations |
| --- | --- | --- | --- | --- | --- |
| Lumen | 1.460 | 1.098 | 0.822 | 0.530 | 0.77 |
| Random | 0.231 | 0.132 | 0.091 | 0.067 | 3.60 |
| Optuna TPE | 0.221 | 0.151 | 0.073 | 0.041 | 1.50 |
| Optuna GP | 0.221 | 0.151 | 0.089 | 0.039 | 1.87 |

Lumen against the three rivals at the four checkpoints: 0 wins, 0 ties, 12 losses (95% paired bootstrap).

### Interaction surface

Regret at the start: 7.140.

| Arm | 5 | 10 | 20 | 40 | Violations |
| --- | --- | --- | --- | --- | --- |
| Lumen | 7.140 | 4.610 | 2.460 | 0.723 | 1.00 |
| Random | 0.585 | 0.419 | 0.301 | 0.200 | 3.73 |
| Optuna TPE | 0.661 | 0.382 | 0.171 | 0.082 | 1.77 |
| Optuna GP | 0.661 | 0.377 | 0.226 | 0.053 | 1.63 |

Lumen against the three rivals at the four checkpoints: 0 wins, 0 ties, 12 losses (95% paired bootstrap).

## Reading

- The Lumen monitor stays within the false-alarm budget in every cell and is untuned. Against CUSUM tuned per setting it loses most cells from 50 labels up.
- The Lumen recipe search loses every scored comparison. It also has the fewest constraint violations on both scored surfaces. At 5 evaluations it has not yet moved from the start, because it names a new elite only after ranking its first population.
- Nothing in the monitor or the search was changed after these numbers were seen. A change needs its own preregistration.
