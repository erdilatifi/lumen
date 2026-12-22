# Drift 6b, dev check

**Dev-only.** This run uses the development seeds of replication 0 in the preregistration's power table; the design was chosen earlier, on seeds 77001 to 77007. It is a check that the committed code reproduces the design work, not evidence for any claim. The scored run has not been made.

- Preregistration: [2026-12-22-drift-monitor-6b.md](../../../../docs/prereg/2026-12-22-drift-monitor-6b.md)
- Plan: [2026-12-22-stage-6b-design.md](../../../../docs/plans/2026-12-22-stage-6b-design.md), section 3.4, step 2
- GitHub Actions run 50988383434, `drift-recipe.yml` with `suite=drift6b` and `seeds=dev`, at commit `91b9e2d36363778a293826c478f936bae8d11b82`
- Seeds: tuning 78000, evaluation 78001, lifetime simulation 78002
- File: `drift-6b.json`, unchanged from the run's artifact, SHA-256 `05d5ec05fe3bdd9e14b8c0187d5a484597ba24a5599d02c5ab05eb04505a6f8b`

All figures below are measured in that run on constructed streams.

## Verdicts on the dev seeds

Lumen-H against CUSUM retuned on the extended grid, over the 64 changed cells with 50 labels or more.

| Hypothesis | Win/tie/loss | Rule | Dev outcome |
| --- | --- | --- | --- |
| H-D1, detection (primary) | 42/18/4 | more wins than losses, at most 8 losses, no cell over budget, H-D3 passes | passes |
| H-D2, delay (secondary) | 19/6/39 | wins at least equal losses | **does not pass** |
| H-D3, guarantee | 10 designs, 0 failed | window bound at most 0.045, simulation agrees | passes |

The delay check is missed clearly: Lumen-H is slower than CUSUM in 39 of 64 cells and faster in 19. H-D2 does not gate H-D1.

| Labels N | Detection w/t/l | Delay w/t/l |
| --- | --- | --- |
| 50 | 16/0/0 | 0/1/15 |
| 100 | 12/4/0 | 1/3/12 |
| 200 | 9/7/0 | 3/1/12 |
| 400 | 5/7/4 | 15/1/0 |

The four detection losses are all at N = 400: three on noisy changes and one on a gradual change, with differences between 0.004 and 0.022. The delay losses are all at N = 50 to 200.

Guarantee: the largest computed window bound is 0.04499 and the largest computed lifetime bound 0.04999. In the simulation of 20,000 unchanged streams per design, the largest share with an alarm is 0.0446 inside the window and 0.0494 over the whole stream of 10 horizons.

## Comparison with replication 0 of the power table

The preregistration's power table used the same tuning and evaluation seeds in its replication 0.

| | Replication 0 | This run |
| --- | --- | --- |
| Detection w/t/l | 42/18/4 | 42/18/4 |
| Delay w/t/l | 17/10/37 | 19/6/39 |
| False-alarm rate | 0.033 to 0.055 | 0.033 to 0.049 |

The false-alarm row for this run is the range of Lumen-H over the 8 unchanged cells with 50 labels or more. The preregistration does not say which cells its range covers.

The detection counts are equal and the delay counts are close. They were not expected to match exactly: replication 0 set its thresholds by Monte Carlo and judged cells with a normal interval, while this run uses the computed bound and the bootstrap. The outcomes agree as well: replication 0 also passed H-D1 and missed H-D2.

## What follows

H-D1 passes on the dev seeds, so the plan's stop rule does not apply. The next step is the independent review, then the one scored run. No setting, seed, grid, bar or rule changes because of this run.
