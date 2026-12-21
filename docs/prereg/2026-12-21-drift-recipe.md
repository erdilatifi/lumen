# Drift and recipe benchmarks

Fixed on 2026-12-21, before any scored run. A later change is a new dated addendum, never an edit. It covers stage 6 of `docs/plans/2026-12-20-next-level-build.md`. Neither the monitor nor the recipe search is changed by this work.

## Drift suite

### Streams

A stream is N binary outcomes, one per sampled label (1 = the label flags an error). N is 15, 50, 100, 200 or 400. The base rate p0 is 0.05 or 0.10 and the raised rate p1 is 0.20 or 0.40. The change point is c = N // 3: labels 0 to c − 1 are drawn at p0.

| Kind | Rate from label c on |
| --- | --- |
| none | p0 for the whole stream (no change) |
| sudden | p1 |
| gradual | linear from p0 at c to p1 at c + ceil((N − c) / 2), then p1 |
| noisy | as sudden, but each block of 10 labels draws its own rate from Beta(20r, 20(1 − r)), r the rate of the sudden stream at that label |
| recurring | p1 and p0 in turns, each for max(1, (N − c) // 3) labels, p1 first |

Each cell (p0, p1, kind, N) holds 1,000 scoring streams; a none cell is (p0, N). All detectors read the same streams.

### Detectors

- **Lumen:** the certificate monitor as shipped (`lumen_stats::Design` and `FixedBet`), with null mean p0, alternative 3·p0 and δ = 0.05. It is not tuned. It is run through `cargo run -p lumen-stats --example drift_monitor`. Its bound is on the false-alarm probability over an unlimited stream, which is stricter than the finite-stream rate the rivals are tuned to.
- **Rivals:** `frouros` 0.9.0 (BSD-3-Clause), in its own Python 3.12 environment: CUSUM, Page-Hinkley, DDM and ADWIN.

### Tuning

Each rival is tuned separately for every (p0, N), on 500 none streams and 500 sudden streams per p1, all from the tuning seed, which shares no stream with scoring. Among the settings whose false-alarm rate on the none streams is at most 0.05, the one with the highest detection rate over both p1 is taken; ties go to the lower mean censored delay, then to the first in grid order. If no setting is within 0.05, the one with the lowest false-alarm rate is taken.

| Rival | Grid |
| --- | --- |
| CUSUM, Page-Hinkley | delta in {0.005, 0.05, 0.1, 0.2}, lambda in {1, 2, 3, 4, 5, 8, 12, 20}, min_num_instances in {1, 10}; Page-Hinkley alpha 0.9999 |
| DDM | drift_level in {1.5, 2, 2.5, 3, 3.5, 4, 5, 6}, warning_level = drift_level − 0.5, min_num_instances in {5, 10, 30} |
| ADWIN | delta in {0.002, 0.01, 0.05, 0.1, 0.2, 0.4, 0.6, 0.9}, clock in {1, 8}, min_window_size 5, min_num_instances 5 |

The tuning seed is 2026122102 and the scoring seed 2026122101.

### Metrics

Only the first alarm of a detector counts.

- **False alarms over the stream's life:** the share of none streams with an alarm, with a 95% Clopper-Pearson interval. For a change stream, the share with an alarm before c is also reported.
- **Detection rate:** the share of all change streams whose first alarm is at label c or later.
- **Median delay:** labels from c to the alarm, counted from 1, among detected streams. Descriptive only.
- **Censored delay:** the delay, or N − c + 1 for a stream that was not detected (including one that alarmed before c).

### Win, tie, loss

For every change cell and rival, the streams are resampled in pairs (2,000 bootstrap draws, percentile 95% interval).

- **Detection:** the difference Lumen − rival in detection rate. A win needs the whole interval above 0, a loss the whole interval below 0; anything else is a tie.
- **Delay:** the difference rival − Lumen in mean censored delay, with the same rule.
- A rival whose scoring false-alarm rate on the none cell (p0, N) has a 95% lower bound above 0.05 is over budget: its cells at (p0, N) are reported but counted as neither win, tie nor loss. The same holds for Lumen.

The counts are reported per rival and per label budget. No correction is made across cells.

### Smallest detectable change

The monitor alone is also run on sudden streams with p1 from p0 + 0.05 in steps of 0.05 up to 0.60, 1,000 streams each, scoring seed. The smallest detectable change at a budget is the smallest p1 with a detection rate of at least 0.9, the monitor's own design target; if none reaches it, that is the result. Labels are also stated as claims at the default audit rate of 0.02 (claims = labels / 0.02).

## Recipe suite

### Arms

The same space, start, budget and seeds for all four. The space is a grid over the five recipe knobs; an arm proposes grid points.

- **Lumen:** `lumen_lab.recipe.search.search` (the evolution and its Thresholdout guard) from the given start, each proposal moved to the nearest grid point, with 100 generations so that the budget and not the generation count stops it. Its recommendation is the guard's elite. Its holdout reads are evaluations like any other.
- **Random:** grid points drawn uniformly without repeats.
- **TPE:** Optuna 5.1.0 `TPESampler`, each knob an integer index.
- **GP:** Optuna 5.1.0 `GPSampler`, each knob an integer index.

All arms use their library or repository defaults. An evaluation is the first read of a (point, slice) pair; a repeat is free. The first evaluation of every arm is the start. The seeds are 100 to 129. An arm stops after 40 evaluations or 2,000 proposals.

### Surfaces

- **Recorded grid:** prior_strength {2, 10, 50}, accept_threshold {0.95, 0.97, 0.99}, rereview {0.05, 0.2, 0.4}, eta {0.001, 0.005, 0.05}, audit_p {0.02, 0.06, 0.1}: 243 points. Each is measured once, on the committed dev shards, seed 0, all subsets, on the stream slice (the objective) and the sim-holdout slice (Lumen's guard): y = mean L\* / 200 + 0.01 · (1 − mean AULC / 100), lower is better. A point violates the constraint if any subset breaks the learn-sim risk rule.
- **noisy** and **interaction:** synthetic, on the grid of six evenly spaced values per knob plus the default. With u the knob's position in [0, 1] and t = (0.7, 0.3, 0.6, 0.2, 0.8), noisy is y = Σ w (u − t)² with w = (1, 0.8, 0.6, 0.4, 0.2), observed with Gaussian noise of standard deviation 0.05; interaction is y = 4 (u0 − u1)² + 2 (u2 + u3 − 1)² + 0.5 Σ (u − t)², observed exactly. Lumen's holdout is an independent noise draw. A point with u3 > 0.75 and u1 < 0.25 violates the constraint; it is observed as the worst feasible value of the surface.

The optimum of a surface is the lowest noiseless value over its feasible points. The start is the feasible point with the highest one (ties: the first in grid order), a deliberately poor recipe.

### Validity, metrics and rule

- An arm whose start is within 1e-9 of the optimum is invalid, and no arm on that surface is scored. A flat recorded grid is reported as having no headroom.
- **Regret** at 5, 10, 20 and 40 evaluations: the noiseless objective of the recommendation so far minus the optimum. For Random, TPE and GP the recommendation is the best observed feasible point; for Lumen it is the elite. A run that stops earlier keeps its last recommendation.
- **Constraint violations:** the number of evaluations of violating points, per run.
- For each surface, checkpoint and rival, the 30 seeds are resampled in pairs (2,000 draws): a win needs the whole 95% interval of rival − Lumen mean regret above 0, a loss the whole interval below 0; anything else is a tie.

## Run

One scored run of each suite on GitHub-hosted Linux (`drift-recipe.yml`), committed with its run id under `benchmarks/results/drift-recipe/`. A run is repeated only for a code defect found by a failing check, and then whole. No setting, seed, margin or rule changes after a number is seen.
