# Drift 6b, scored run

The one scored run of [2026-12-22-drift-monitor-6b.md](../../../docs/prereg/2026-12-22-drift-monitor-6b.md). All figures are measured in it on constructed streams.

- GitHub Actions run 51104234212, `drift-recipe.yml` with `suite=drift6b` and `seeds=scored`, at commit `fcf870dcbbdbf4e6314894627d81f0a3e699417f`
- Seeds: scoring 2026122211, tuning 2026122212, lifetime simulation 2026122213
- File: `drift-6b.json`, unchanged from the run's artifact, SHA-256 `9622e9bb01bbdf3e1109dc5087d139ab76ce0936bcd316a956d5270665b847d5`

A first dispatch, run 51098267736 at commit `dbe352c5a44b9f1074abc00c995c68496ba5ed8f`, was cancelled from outside while the suite was running. It uploaded no result file. The preregistration allows a new dispatch for such a stop. No file under `crates/` or `.github/` differs between the two commits, and no setting changed.

## Verdicts

Lumen-H against CUSUM retuned on the extended grid, over the 64 changed cells with 50 labels or more.

| Hypothesis | Win/tie/loss | Rule | Outcome |
| --- | --- | --- | --- |
| H-D1, detection (primary) | 44/20/0 | more wins than losses, at most 8 losses, no cell over budget, H-D3 passes | **passes** |
| H-D2, delay (secondary) | 23/10/31 | wins at least equal losses | **does not pass** |
| H-D3, guarantee | 10 designs, 0 failed | window bound at most 0.045, simulation agrees | **passes** |

Lumen-H finds changes at least as often as CUSUM in every such cell, and it is slower more often than it is faster.

| Labels N | Detection w/t/l | Delay w/t/l |
| --- | --- | --- |
| 50 | 16/0/0 | 6/8/2 |
| 100 | 13/3/0 | 8/0/8 |
| 200 | 9/7/0 | 4/2/10 |
| 400 | 6/10/0 | 5/0/11 |

Guarantee: the largest computed window bound is 0.04497 and the largest computed lifetime bound 0.04997. In the simulation of 20,000 unchanged streams per design, the largest share with an alarm is 0.0475 inside the window and 0.0518 over the whole stream of 10 horizons. The preregistration fails a design only when the one-sided 99% lower bound of the simulated share is above its limit, and none is.

On the 8 unchanged cells with 50 labels or more, the measured false-alarm rate is 0.028 to 0.057 for Lumen-H and 0.020 to 0.044 for CUSUM. No cell is over budget.

## What this does not show

The streams are constructed. Nothing in the server or command line uses Lumen-H; wiring it in needs a review and the owner's decision.
