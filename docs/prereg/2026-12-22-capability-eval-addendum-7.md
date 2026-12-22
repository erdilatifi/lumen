# Capability eval, addendum 7: H-D tunes Page-Hinkley on runs it also reports

Dated 2026-12-22. Written after the scored run 50780878105 (commit a93a9c0) and before any rerun. It discloses a flaw found by reading the code. It changes no published number, verdict, margin, level, rival, seed, data, selection rule, pass rule or safety rule.

## What the code does

`python/lumen_lab/capeval/h2h_drift.py`, function `run`:

- `calibration` takes the no-drift (`quiet_rows`) runs of the first seed in `compare.seeds_for(smoke)`. In a scored run that is seed 0 of `common.SEEDS = (0, 1, 2, 3, 4)`, three runs, one for each drift pair.
- `chosen(calibration)` picks Page-Hinkley's delta and lambda: the first setting, in grid order, whose false-alarm rate on those three runs is at most 0.05. On three runs that means no alarm on any of them.
- The reported quiet rate of `page_hinkley` is then computed over the no-drift runs of every seed, 0 to 4. That covers 15 runs, and the 3 of seed 0 that chose the setting are among them.

The preregistration (`2026-12-16-capability-eval.md`, H-D) chose the setting "on the no-drift runs of seed 0 only". It does not say that those runs leave the reported rate, and the code keeps them in it. The 3 tuning runs have no alarm by construction, so the published safety rate of Page-Hinkley (0.0 over 15 runs, delta 0.005, lambda 2.0) is biased downward by an amount that was not measured.

## Effect

Not measured. The published H-D row stands unchanged: `no signal`, because the median delay is never for both arms. The safety check is passed by both arms, with Lumen's false-alarm rate at 0.0. The bias touches only Page-Hinkley's safety rate. The primary statistic gives no signal whatever that rate is, so the verdict cannot move because of it. No rerun is made now.

## Rule for any later H-D run

Every rival setting, and any setting of Lumen's, is chosen on seeds that are never in the reported runs. A later H-D run needs a dated addendum that fixes those tuning seeds before it is dispatched. The same rule holds in the Stage 6b drift preregistration (`2026-12-22-drift-monitor-6b.md`).
