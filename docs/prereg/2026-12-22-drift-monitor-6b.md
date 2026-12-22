# Preregistration: Stage 6b, a horizon drift monitor against tuned CUSUM

Written on 2026-12-22, before any code for this monitor and before any scored number for it. It adds to `2026-12-21-drift-recipe.md`; that file and its recorded results (run 50831079518, code a133067, `benchmarks/results/drift-recipe/`) stay as they are.

## Why

Stage 6 found the shipped monitor (`lumen_stats::Design` with `FixedBet`) behind frouros CUSUM: over the 64 cells with 50 labels or more, on detection 2 wins, 13 ties and 49 losses, on delay 1, 11 and 52; over all 80 cells, 2, 14 and 64 on detection and 1, 12 and 67 on delay (measured, run 50831079518). Plan step 6.2 asks for one preregistered change, tested on new seeds, whose anytime false-alarm guarantee holds.

## Causes of the recorded loss

1. **Early spending.** The shipped threshold is calibrated so that the false-alarm probability over an unlimited stream is at most 0.05, and most of that is spent in the first ~100 labels. Its false-alarm rate is 0.011 and 0.017 at 15 labels and 0.037 to 0.050 at 100 to 400 labels (measured, run 50831079518). The metric counts an alarm before the change point c = N//3 as a miss, so early spending caps detection: 0.955 and 0.946 at N = 400, p1 = 0.4, where CUSUM reaches 1.0 (measured).
2. **The pre-change hole.** The fixed-bet wealth is not reflected. Before the change, its log wealth drifts down by about 0.036 nats a label at p0 = 0.05 and about 0.08 at p0 = 0.10 (estimate: the expected log increment at the shipped bets). By c = 133 that is a hole of about 10.7 nats at p0 = 0.10 that the change must first refill.
3. **Rival timing.** frouros CUSUM, tuned per (p0, N), raises almost no false alarm before c at N ≥ 100 (0 to 0.00125), and its median false alarm falls near 0.8 N (dev-only, seed 77005). The Stage 6 metric credits any alarm at or after c, including a late false alarm, as a detection.
4. **Tuning asymmetry.** Every rival was tuned per (p0, N) on the tuning streams; the shipped monitor has one setting.

The metric is kept as it is. Crediting only alarms within a delay window would change a published rule and is listed as an owner decision, not used here.

## The monitor: Lumen-H

For a null rate p0 and an alternative a = m · p0, the monitor keeps a walk reflected at zero:

S_0 = 0, S_t = max(0, S_{t−1} + ℓ(x_t)), with ℓ(1) = ln(a / p0) and ℓ(0) = ln((1 − a) / (1 − p0)).

This is the log of a Kelly bet on a, reflected at zero (a CUSUM of the exact likelihood ratio for a known p0). Over a design horizon H, it alarms at the first label t (0-based) with S_{t+1} ≥ h + γ (1 − t / H). The threshold falls linearly from h + γ to h, so little of the budget is spent early. At label H the walk is dropped and a fresh shipped `FixedBet` from `Design::new(p0, 3 p0, 0.005)` starts on the labels from H on.

**Guarantee.** For a stream with rate at most p0 throughout, the probability of any alarm over the whole unlimited stream is at most 0.05: at most 0.045 in [0, H) by the bound below, plus at most 0.005 after H by the shipped lifetime calibration (`lifetime_false_alarm`), by the union bound. This is the same published guarantee as the shipped monitor, so no published rule changes.

**Window bound.** The probability of an alarm in [0, H) is computed by a dynamic program over S on a grid of width 0.001 nats. Both increments are rounded up to the grid and each threshold is rounded down to it. The reflected walk is non-decreasing in its start state and the alarm set is upward closed, so the grid walk dominates the true one and the program returns an upper bound. h is the smallest value found by bisection (tolerance 1e-4) whose bound is at most 0.045.

**Settings.** m ∈ {1.5, 2, 3, 4} and γ ∈ {0, 1, 2, 4, 6, 8}, with H = N, tuned per (p0, N) under the rule the rivals use (below). The untuned default for the book is H = 400, m = 2, γ = 4.

### Why this design and not the others

Development simulations, all dev-only, on scratch seeds that the scored run never uses. They ran against the committed CUSUM settings unless noted, at N ≥ 50 (64 cells), and gave detection wins/ties/losses as follows.

| Candidate | Guarantee | Detection w/t/l | Seed |
|---|---|---|---|
| Shipped monitor | lifetime 0.05 | 4/9/51 | 77001 |
| Mixture over bets, threshold ln 20 | lifetime 0.05 (Ville) | 1/3/60 | 77001 |
| Mixture over start times, threshold ln 20 | lifetime 0.05 (Ville) | 1/6/57 | 77001 |
| Floor-reflected wealth, lifetime threshold | lifetime 0.05 | 3/12/49 | 77002 |
| Alpha-spending schedules, lifetime bound | lifetime 0.05 | 14/24/26 to 19/17/28 | 77004 |
| Reflected walk, one setting, window calibrated per N | window only (changed rule) | 24/14/26 to 37/7/20 | 77003 |
| Lumen-H tuned per (p0, N), H = N | lifetime 0.05 | 44/18/2 | 77006/77007 |

Two findings decided the choice. First, the Ville threshold ln(1/δ) is loose for Bernoulli streams, and every mixture lost more cells than the exactly calibrated shipped monitor. Second, reflection alone does not win: the loss closed only when the false-alarm budget was spent late (the falling threshold) and the monitor was tuned like the rivals. Lumen-H keeps the shipped lifetime guarantee, which a window-only calibration would have dropped.

## Hypotheses

- **H-D1 (primary, detection).** Over the 64 cells with N ≥ 50 (p0 ∈ {0.05, 0.10}, N ∈ {50, 100, 200, 400}, p1 ∈ {0.2, 0.4}, kinds sudden, gradual, noisy, recurring), Lumen-H against CUSUM retuned on the extended grid has more detection wins than losses, has at most 8 losses, and is over budget on none of the 8 (p0, N) none-stream cells.
- **H-D2 (secondary, delay).** Over the same 64 cells, Lumen-H's censored-delay wins are at least its losses.
- **H-D3 (guarantee).** Every tuned design and the default has a computed window bound of at most 0.045, and the long-stream simulation below agrees with it.

The bars are not easier than Stage 6's. The per-cell rule, the bootstrap, the over-budget rule and the metric are Stage 6's, unchanged. The rival's grid is a superset of the Stage 6 grid, so CUSUM can only tune better. The cells with N = 15 are reported without a bar, because no monitor reached detection 0.9 there at base 0.10 in Stage 6.

## Data and seeds

Streams come from `drift_suite.streams` unchanged (Bernoulli, kinds none, sudden, gradual, noisy, recurring, c = N//3). New seeds:

- scoring 2026122211, 1,000 streams a cell;
- tuning 2026122212, 500 none streams and 500 sudden streams per p1 for each (p0, N);
- lifetime simulation 2026122213.

None of these equals the Stage 6 seeds (2026122101, 2026122102) or a development seed (77001 to 77007, 78000 to 78032). The window bound uses no seed. Every rival setting and every Lumen-H setting is chosen on the tuning seed only, and no tuning stream is ever among the reported runs: detection, delay and false-alarm rates are read on the scoring seed, and the guarantee check on the lifetime seed. The dev check follows the same split: tuning 78000, evaluation 78001 (which also seeds the bootstrap), lifetime simulation 78002.

## Unit of analysis

The cell (p0, N, p1, kind). Inside a cell, the stream is the unit: Lumen-H and the rival see the same 1,000 streams, and differences are paired.

## The rival at its best setting

frouros 0.9.0 `CUSUM`, as recorded, tuned per (p0, N) on the tuning streams over delta {0, 0.001, 0.005, 0.05, 0.1, 0.2} × lambda {1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20} × min_num_instances {1, 10}: 132 settings. The Stage 6 grid had 64, and its low edge (delta 0.005) was picked in 6 of 10 (p0, N) cells, 5 of the 8 with N ≥ 50 (measured, run 50831079518, `tuning`). Tuning rule (Stage 6's, applied to both arms): among settings with tuning false-alarm rate at most 0.05, the highest mean detection over the two sudden sets; ties go to the lower mean censored delay, then to grid order. Grid order is `itertools.product` in the order listed: delta, then lambda, then min_num_instances for CUSUM, as `drift_suite.grid` does; mult, then γ for Lumen-H. If no setting meets the budget, the one with the lowest false-alarm rate, then the highest detection. Page-Hinkley, DDM and ADWIN are rerun on the new seeds with their Stage 6 grids and reported without a bar.

## Test and rule

For each cell, rival and measure, the 1,000 paired streams are resampled with replacement (2,000 draws, numpy `default_rng` seeded with the scoring seed, as `drift_suite.paired_interval` does). Detection difference: Lumen-H minus rival. Censored-delay difference: rival minus Lumen-H, where a stream with no alarm at or after c has delay N − c + 1. A win needs the whole 95% percentile interval above 0, a loss the whole interval below 0; anything else is a tie. An arm is over budget in a (p0, N) cell if the lower end of the two-sided 95% Clopper-Pearson interval of its none-stream false-alarm rate is above 0.05; every change cell of that (p0, N) then counts as over budget for that pair, neither a win nor a loss, as in Stage 6.

H-D3 simulation: for each p0 and each design used (the 8 tuned designs and the 2 defaults), 20,000 null streams of length 10 H. Each design fails if the one-sided 99% Clopper-Pearson lower bound of the empirical rate is above the computed window bound in [0, H), or above 0.05 over the whole stream. The DP is also checked by exact enumeration of every sequence for H ≤ 16 (a unit test).

H-D1 passes only if H-D3 passes. H-D2 is a separate claim and does not gate H-D1. No correction for more than one test is applied: H-D1 is the one primary claim.

## Simulated power

Dev-only, 4 replications, tuning, evaluation and calibration seeds 78000 + 10r, 78001 + 10r and 78002 + 10r for r = 0 to 3. The threshold was calibrated by Monte Carlo at 0.045 on 20,000 null paths, not by the DP. Cells used a normal interval instead of the bootstrap. The rival was CUSUM retuned on the extended grid.

| Replication | Detection w/t/l | Delay w/t/l | False alarm range |
|---|---|---|---|
| 0 | 42/18/4 | 17/10/37 | 0.033 to 0.055 |
| 1 | 40/22/2 | 28/10/26 | |
| 2 | 42/21/1 | 19/5/40 | |
| 3 | 39/22/3 | 38/12/14 | |

H-D1 passed in 4 of 4 replications, with losses between 1 and 4 against the cap of 8 (estimate: power above 0.9). H-D2 passed in 2 of 4 (estimate: power near 0.5). Delay is the weaker claim: the falling threshold trades early alarms, which the metric counts as misses, for later ones. The DP bound is conservative, so the scored false-alarm rates should sit at or below the Monte Carlo ones; that can only lower power slightly. These numbers come from local scratch scripts that are not committed; the builder's dev check (in the plan) reproduces them on the same development seeds before the scored run.

## Also reported, no bar

The shipped monitor on the new seeds; all 80 cells including N = 15; the smallest detectable change (the p1 at which detection reaches at least 0.9) for the default Lumen-H, the shipped monitor and tuned CUSUM, on the Stage 6 p1 ladder, for the book; the tuned settings; and the window bound for every design.

## Stopping rule

One scored run on GitHub-hosted Linux, committed with its run id under `benchmarks/results/drift-6b/`. A run that stops for a reason outside the code is dispatched again. A code defect found by a failing check is fixed, recorded in a dated addendum here, and the whole run is repeated. No setting, seed, grid, bar or rule changes after a scored number is seen.

## Default

Lumen-H is a new `lumen-stats` type that nothing in the server uses. It stays off until H-D1 and H-D3 pass and a review approves wiring it in (plan rule 7). Adopting a design horizon in the product is an owner decision.
