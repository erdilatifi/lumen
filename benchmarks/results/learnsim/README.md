# learn-sim S4 results

Preregistration: `docs/prereg/2026-12-15-learn-sim.md` (committed before any file here). Data: the committed Linux CI dev shards `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards` (run 48291373993). No test or lock split, no dataset text. The label model is the Rust one, called through `lumen learn fit` and `lumen learn estimate` (debug build of this branch's `lumen`). These runs were made on Windows; the arithmetic is the label model's and does not depend on `lumen verify`, but treat them as non-gating until the CI smoke job reproduces the smoke file on Linux.

Commands, from `python/`, with `LUMEN_BIN` set to that binary:

```
lumen-lab learnsim check --seeds 0 1 2 3 4 --replicates 100 --out ../benchmarks/results/learnsim/2026-12-15-checks.json
lumen-lab learnsim run --preset smoke --out ../benchmarks/results/learnsim/2026-12-15-smoke.json
lumen-lab learnsim run --preset full --out ../benchmarks/results/learnsim/2026-12-15-full.json
lumen-lab learnsim pm2 --seeds 0 1 2 3 4 --out ../benchmarks/results/learnsim/2026-12-15-pm2.json
```

Every number is in those files with its config and seed. The files are written compact (one line); read them with `python -m json.tool` or `jq`. Their `provenance` names the shards by repo-relative path and by run id 48291373993, so a clean checkout reproduces them with the commands above. The full grid is 310 runs (5 seeds) in 784 s; the smoke grid is 8 runs in 6 s.

## Harness checks (prereg)

| Check | Result | Verdict |
| --- | --- | --- |
| V1 `none` reproduces shipped dev BAcc within 0.1 | 68.195 against 68.20 (difference -0.005); eval slices 68.82 | pass |
| V2 trusted-label error at gap 0.6 at most 0.05 | 0.0555 over 5 seeds (0.0209 at gap 0, 0.0682 at 0.6, 0.1931 at 1.2 in the PM-3 stand-in sweep) | **fail** |
| V3 audit-only 95% interval covers the true error in at least 90% of 500 cases | 0.952 (active inference 0.940) | pass |
| V4 same seed, same bytes | tested by `test_smoke_grid_runs_and_is_reproducible` | pass |
| V5 `oracle` mean eval BAcc at least `none` | mean difference -0.33 over 5 seeds | **fail** |
| V6 smoke inside the CI limit | 6 s locally; the CI job records its own time | see PR |

V2 fails because natural items are harder than controls: labeller weights come from controls, which overstate natural accuracy. The error rises with the gap (0.021, 0.068, 0.193), which is the synthetic-control optimism of design section 6 and the reason PM-3 matters. The label model is not touched here. Gates use `UCB(R_obs) + m` (design 5.5), so the label-error excess is charged to the gate and not hidden; S5 is required to take m from natural-item evidence.

V5 fails with the stand-in. The stand-in is a score-cut selector and never beats the product's own verdict by enough to be chosen on most collections; where it is chosen the small eval slices decide the sign (seed 4: AggreFact-CNN has 91 eval claims with about 5 unsupported, and BAcc falls from 70.3 to 46.7 when the oracle switches). The `oracle` arm is therefore not a ceiling for S5: S5 replaces it with the oracle version of its own recipe.

## Planned fixes

V2 and V5 failed and are recorded as failed.

- V2:
  - (a) S4b plants controls from the same score band as real queued claims (difficulty matching in S2's planter).
  - (b) S4b adds a difficulty-corrected reviewer accuracy to the label model: weight control outcomes by difficulty, or estimate reliability on the hard controls only.
  - (c) V2 is rerun under the same prereg and recorded as a new ledger row. The harness already takes the control difficulty profile as input: `Config.control_gap` and `Config.control_spread` (default 0, today's behaviour) shift the logit accuracy of controls by `control_gap + |N(0, control_spread)|`; matching natural items is `control_gap=0.6`, `control_spread=0.5`.
  - (d) Until then, S5 gates charge `UCB(R_obs) + m`, with m taken from natural-item evidence.
- V5: S5 replaces the oracle arm with the oracle version of its own recipe.

## What the full grid shows (mean over seeds 0 to 4, all 11 collections)

Eval BAcc of `none` is 69.11. With budget `all`, active+audit sampling and no adversary, `standin` ends at 68.96 and `oracle` at 68.85, with 21 and 22 promotions judged false across the seeds. Neither arm learns anything useful, as expected of a plumbing stand-in; the figures exist to show that the metrics, promotions, violations and adversary deltas flow end to end. Budgets of 5 and 10 per day leave no labeller with the 20 answered controls the label model needs, so `none` and `standin` see no trusted labels there (cold start); at 10 a day the stream yields about 12 to 26 labels per collection.

## PM-2

Prior strength kappa against the prior mean and the true honest mean, with 10% spammers and with 10% T2 adversaries, seeds 0 to 4 (`2026-12-15-pm2.json`). Trusted-wrong totals by kappa: 22,437 (kappa 2), 25,736 (5), 30,999 (10), 34,967 (20), 47,121 (50), against trusted totals of 341,719, 351,228, 367,682, 389,416 and 426,598. By the prereg rule (fewest wrong with at least half the best yield) the recommendation is kappa 2, which trades yield for fewer wrong labels. The shipped default is 10.

## PM-3

Pending. The B3 blind-review agreement files and `b3-label-check` sheets are not on this machine or in the repository. The gap sweep above stands in for it.

## Not done here

H1 to H9 belong to S5 to S7. The drift scenario's alarm needs S5's e-process: `lumen_lab.learnsim.metrics.detection_delay` and `false_alarms` are in place and tested.
