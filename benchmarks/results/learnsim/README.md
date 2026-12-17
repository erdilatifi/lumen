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
| V1 `none` reproduces shipped dev BAcc within 0.1 | 68.195 against 68.20 (difference -0.005); eval slices 68.82. Windows debug, superseded by the Linux run 49595390353 (row below) | pass |
| V2 trusted-label error at gap 0.6 at most 0.05 | 0.0555 over 5 seeds (0.0209 at gap 0, 0.0682 at 0.6, 0.1931 at 1.2 in the PM-3 stand-in sweep). Windows debug, superseded by the Linux run 49595390353 (row below) | **fail** |
| V3 audit-only 95% interval covers the true error in at least 90% of 500 cases | 0.952 (active inference 0.940). Windows debug, superseded by the Linux run 49595390353 (row below) | pass |
| V4 same seed, same bytes | tested by `test_smoke_grid_runs_and_is_reproducible` | pass |
| V5 `oracle` mean eval BAcc at least `none` | mean difference -0.33 over 5 seeds | **fail** |
| V1 on Linux (run 49595390353, commit a924cfb71f1fe5cac2a1a06c91a4a6832aa8a5ec, `linux-checks.json`) | difference -0.005 | pass |
| V2 on Linux, same config and seeds as the first V2 row (`linux-checks.json`) | 0.0555 at gap 0.6: the Windows number reproduces to four digits, still the unmatched controls and the pooled model | **fail** (superseded by the S4b rerun below) |
| V3 on Linux (`linux-checks.json`) | 0.952 (active inference 0.940) | pass |
| V5 on Linux (`linux-checks.json`) | mean difference -0.33 | **fail** |
| V6 smoke inside the CI limit | 6 s locally; the CI job records its own time | see PR |

V2 fails because natural items are harder than controls: labeller weights come from controls, which overstate natural accuracy. The error rises with the gap (0.021, 0.068, 0.193), which is the synthetic-control optimism of design section 6 and the reason PM-3 matters. The label model is not touched here. Gates use `UCB(R_obs) + m` (design 5.5), so the label-error excess is charged to the gate and not hidden; S5 is required to take m from natural-item evidence.

V5 fails with the stand-in. The stand-in is a score-cut selector and never beats the product's own verdict by enough to be chosen on most collections; where it is chosen the small eval slices decide the sign (seed 4: AggreFact-CNN has 91 eval claims with about 5 unsupported, and BAcc falls from 70.3 to 46.7 when the oracle switches). The `oracle` arm is therefore not a ceiling for S5: S5 replaces it with the oracle version of its own recipe.

Gates use the Linux numbers only. The Windows debug rows above stay in the file as the record of the first run and are superseded by the Linux run 49595390353.

## V2 rerun with difficulty-matched controls and the band-aware model (S4b)

Same prereg (`docs/prereg/2026-12-15-learn-sim.md`), same seeds 0 to 4, no adversary or spammer, target 0.05 unchanged. Run 49595390353 (Linux, release build, commit a924cfb71f1fe5cac2a1a06c91a4a6832aa8a5ec), file `linux-v2-rerun.json`. Command, from `python/`, with `LUMEN_BIN` set to a release `lumen`:

```
lumen-lab learnsim v2 --seeds 0 1 2 3 4 --out ../benchmarks/results/learnsim/linux-v2-rerun.json
```

The V2 check design is the prereg's (random sampler, all labels); the sweep design is active+audit as in the PM-3 stand-in. Trusted-label error (trusted claims in brackets), summed over the seeds. "Matched" controls use `control_gap = gap`, `control_spread = 0.5`; "banded" is the S4b model fed per-band control tallies and item bands.

| Design | Controls | Model | gap 0 | gap 0.6 | gap 1.2 |
| --- | --- | --- | --- | --- | --- |
| V2 check | unmatched | pooled (the failed row) | 0.0189 (20085) | 0.0555 (17023) | 0.1583 (14000) |
| V2 check | matched | pooled | 0.0100 (14535) | 0.0198 (1915) | 0.0000 (35) |
| V2 check | matched | banded | 0.0081 (7621) | **0.0098 (918)** | 0.0000 (70) |
| V2 check | unmatched | banded | 0.0084 (9086) | 0.0266 (7955) | 0.0844 (6555) |
| sweep | unmatched | pooled | 0.0209 (21501) | 0.0682 (19496) | 0.1931 (19048) |
| sweep | matched | pooled | 0.0255 (17901) | 0.1028 (6486) | 0.1191 (2443) |
| sweep | matched | banded | 0.0280 (12321) | 0.0540 (4708) | 0.1468 (974) |
| sweep | unmatched | banded | 0.0189 (13433) | 0.0486 (13057) | 0.1541 (13596) |

Result. V2 as preregistered (V2 check, gap 0.6) now passes: 0.0098 with matched controls and the band-aware model, 0.0266 with the band-aware model alone, against 0.0555 before. The cost is yield: the trusted count falls from 17023 to 918 (matched) or 7955 (unmatched, where the model gives hard bands no weight because no hard control exists). In the sweep design at gap 0.6 the error is 0.0540 with matched controls (just over 0.05) and 0.0486 with unmatched controls and the band-aware model; at gap 1.2 every condition that keeps real yield is far above 0.05 (0.147 and 0.154). Read plainly: the band model removes the optimism at the gap the prereg names, at a large yield cost, and it does not make labels safe at gap 1.2 or in the active-sampling design with matched controls. What would close the rest: more natural controls (the 50-control floor lifts the population cap), a two-labeller rule for hard-band claims, and S5 charging the label error to its gates with `m` below.

`m` for S5: gates use `UCB(R_obs) + m` with `m = max(miss_bound.upper from lumen learn fit, 0.055)` at the reviewed gap of 0.6 (0.055 is the largest trusted-label error at gap 0.6 across the rows above, rounded up), and `m = 0.15` as the stress setting for gap 1.2.

## Planned fixes

V2 and V5 failed and are recorded as failed.

- V2:
  - (a) S4b plants controls from the same score band as real queued claims (difficulty matching in S2's planter).
  - (b) S4b adds a difficulty-corrected reviewer accuracy to the label model: weight control outcomes by difficulty, or estimate reliability on the hard controls only.
  - (c) V2 is rerun under the same prereg and recorded as a new ledger row. The harness already takes the control difficulty profile as input: `Config.control_gap` and `Config.control_spread` (default 0, today's behaviour) shift the logit accuracy of controls by `control_gap + |N(0, control_spread)|`; matching natural items is `control_gap=0.6`, `control_spread=0.5`.
  - Status: (a), (b) and (c) are done in S4b, see the rerun section above. The hard-controls-only fallback in (b) was not needed.
  - (d) S5 gates charge `UCB(R_obs) + m`, with m taken from natural-item evidence.
- V5: S5 replaces the oracle arm with the oracle version of its own recipe.

## What the full grid shows (mean over seeds 0 to 4, all 11 collections)

Eval BAcc of `none` is 69.11. With budget `all`, active+audit sampling and no adversary, `standin` ends at 68.96 and `oracle` at 68.85, with 21 and 22 promotions judged false across the seeds. Neither arm learns anything useful, as expected of a plumbing stand-in; the figures exist to show that the metrics, promotions, violations and adversary deltas flow end to end. Budgets of 5 and 10 per day leave no labeller with the 20 answered controls the label model needs, so `none` and `standin` see no trusted labels there (cold start); at 10 a day the stream yields about 12 to 26 labels per collection.

## PM-2

Prior strength kappa against the prior mean and the true honest mean, with 10% spammers and with 10% T2 adversaries, seeds 0 to 4 (`2026-12-15-pm2.json`). Trusted-wrong totals by kappa: 22,437 (kappa 2), 25,736 (5), 30,999 (10), 34,967 (20), 47,121 (50), against trusted totals of 341,719, 351,228, 367,682, 389,416 and 426,598. By the prereg rule (fewest wrong with at least half the best yield) the recommendation is kappa 2, which trades yield for fewer wrong labels. The shipped default is 10.

## PM-3

Pending. The B3 blind-review agreement files and `b3-label-check` sheets are not on this machine or in the repository. The gap sweep above stands in for it.

## Not done here

H1 to H9 belong to S5 to S7. The drift scenario's alarm needs S5's e-process: `lumen_lab.learnsim.metrics.detection_delay` and `false_alarms` are in place and tested.

## S5: the L1 recipe on Linux

Run 49664780352 (`learnsim-linux`, pull request 63, recipe at commit 0d676d8, ACI eta 0.02), rules from the prereg addendum of 2026-12-15, committed before the run. Files: `linux-s5-first.json`, and `linux-checks-s5-first.json` for V5.

```
lumen-lab learnsim s5 --seeds 0 1 2 3 4 --replicates 100 --out ../benchmarks/results/learnsim/linux-s5.json
lumen-lab learnsim check --seeds 0 1 2 3 4 --replicates 100 --out ../benchmarks/results/learnsim/linux-checks.json
```

| Target | Result | Verdict |
| --- | --- | --- |
| H1: `l1` raises BAcc on at least 3 subsets after 200 labels and lowers none | 0 better and 0 worse on each of 5 seeds | **fail** |
| H1 redesign: `l1-all`, every trusted label | 0 better and 0 worse on each of 5 seeds | **fail** |
| H4: no false promotion | `l1`: 0 of 146 promotions | pass |
| H4 redesign (not needed): `l1-gated` | 0 promotions, so it shows nothing. `l1-all`, reported beside it, made 42 false promotions of 667 | - |
| H6: median alarm delay at most 300 claims, false-alarm rate at most 0.05 | `l1`: no alarm in any of 15 drift runs, false-alarm rate 0 | **fail** |
| H6 redesign: `l1-all` | alarms in 4 of 15 runs, 9 alarms before the switch across the runs, no finite median; false-alarm rate 0 | **fail** |
| V5: `oracle` (the same recipe on true labels) at least `none` | mean difference -0.15 | **fail** |

Read plainly: L1 on this stream does not help. A collection gets 4 to 19 audit labels, under the 50 that Venn-Abers needs, and no looser cut can be certified because the gate charge `m` (at least 0.055) exceeds the cap of 0.05, so the recipe can only tighten. The audit-fed e-process has too few labels to see drift. These targets are not relaxed; one redesign each was run and no more.

**PM-5** (ACI step, arm `l1-all`). Time in violation and final BAcc by eta: 0.005: 0, 69.10; 0.01: 0, 69.09; 0.02: 0.015, 68.87; 0.05: 0.023, 67.61; 0.1: 0.025, 65.24. The prereg rule chooses 0.005, and the default changes from 0.02 to 0.005 in this pull request. The H rows above were measured at 0.02; the review rerun below uses 0.005.

**PM-7** (Thresholdout noise and query budget, stricter cuts queried against a holdout of 100 claims; 100 replicates a cell). Target: at most 0.05 of passes false. **Missed in every cell.** Share of passes false by noise, over budgets 5 to 50: 0: 0.27 to 0.28; 0.005: 0.35 to 0.37; 0.01: 0.33 to 0.40; 0.02: 0.39 to 0.43; 0.05: 0.48. At the defaults (noise 0.01, budget 20) it is 0.40, with a false pass in 0.54 of runs. A holdout of 100 claims is too small to separate close cuts, and noise only adds to it. Defaults are unchanged. This probe calls the gates on stricter cuts; in production a tightening move needs no gate, and no looser move can pass.

**Gap remedy** (two-labeller rules for hard-band claims, sweep design). Kept only if the gap 1.2 trusted-label error is at most 0.05 without losing more than half the trusted labels. Matched controls at gap 1.2: none 0.147 (974 trusted), two 0.153 (946), unanimous 0.129 (822). Unmatched: 0.154 (13596), 0.112 (11096), 0.127 (10820). **Not met; the rule is not added to the label model.** At gap 0.6 it does not help either (matched 0.054, 0.067, 0.067).

### Review rerun

Written before the rerun. The S5 review found code defects, so under the prereg's stopping rule the whole S5 set is rerun once, with nothing else changed: same seeds, replicates, arms, redesigns and targets. The redesigns of the addendum (`l1-all` for H1 and H6, `l1-gated` for H4) were already used in run 49664780352; no new redesign is added, and the prereg names none for PM-7. The ACI step is the PM-5 choice, 0.005, now the default.

Defects fixed before the rerun:

- The certified cut counted unshipped claims scored at or above the shipped cut as released at every looser cut, although the verdict rule never releases them. Labelled supported, they made the Learn-then-Test risk look lower than it is. Latent here, because the noise charge closes loosening.
- G2 and the non-inferiority check compared a Thresholdout answer, often the training value, with the champion's value from another read or the raw holdout, so the two sides came from different samples. Both now read the paired change, candidate minus champion. It affects PM-7 and `l1-gated`.
- A loosening candidate that cannot pass G3 (charge above the cap) still spent a holdout query; repeated after every label, it used up the holdout and blocked the calibration gate. It is now refused without a query.
- The harness never retired a holdout whose query budget was spent; the store does, and draws a new one from fresh labels. The harness now does the same.
- Store only (no learn-sim effect): the drift monitor ordered audit labels by claim time and dropped, after a rollback, labels that arrived later for older claims.

Run 49684206978 (`learnsim-linux`, pull request 63, recipe at commit 5c022ee, ACI eta 0.005), same commands as above. Files: `linux-s5.json`, and `linux-checks-s5.json` for V5. This is the one rerun; no target is relaxed and nothing more is run.

| Target | First run | Review rerun | Verdict |
| --- | --- | --- | --- |
| H1: `l1` | 0 better, 0 worse on each seed | 0 better, 0 worse on each seed | **fail** |
| H1 redesign: `l1-all` | 0 better, 0 worse | 0 better, 0 worse | **fail** |
| H4: `l1` | 0 false of 146 | 0 false of 146 | pass |
| H4: `l1-all` (reported beside it) | 42 false of 667 | 0 false of 669 | - |
| H4 redesign: `l1-gated` | 0 promotions | 0 promotions (no scope reaches a holdout on audit labels) | - |
| H6: `l1` | no alarm in 15 drift runs, false-alarm rate 0 | no alarm in 15, false-alarm rate 0 | **fail** |
| H6 redesign: `l1-all` | alarms in 4 of 15, 9 early | alarms after the switch in 5 of 15 (delays 62, 221, 463, 504, 559), 11 early, no finite median, false-alarm rate 0 | **fail** |
| V5: `oracle` minus `none` | -0.15 | -0.014 | **fail** |
| PM-7: share of passes false (target 0.05) | 0.27 to 0.48 | 0.21 to 0.31 | **missed** |

PM-5 again chooses 0.005 (time in violation 0 and final BAcc 69.10). The review fixes do not change the cut path of `l1`, `l1-all` or `oracle`: their cuts move only by ungated tightening and rollback. So the fall in `l1-all` false promotions and in the V5 gap comes from the smaller ACI step; with eta 0.02 one error raised the cut by 0.019, enough to drop BAcc by more than a point on a small eval slice. PM-7 at the defaults (noise 0.01, budget 20) is 0.24, with a false pass in 0.41 of runs; at noise 0 it is 0.24 at every budget. PM-7 does not depend on eta, so its fall comes from the paired reads; the rest come from a 100-claim holdout that cannot tell close cuts apart, so the target is missed for a reason no noise or budget in the grid fixes. The gap remedy numbers are unchanged, as expected, since no label-model code changed.

## S5b: H7 and H9 on Linux (first run, superseded)

Run 49693199799 (`learnsim-linux`, pull request 64, commit 0455d6c), rules from the prereg addendum of 2026-12-16, committed before the run. File: `linux-s5b-first.json` (renamed after the review rerun).

```
lumen-lab learnsim s5b --seeds 0 1 2 3 4 --out ../benchmarks/results/learnsim/linux-s5b.json
```

**H7** (L0 memory on repeat traffic; every seed must lower error on known repeats to at most the labeller error rate and lower risk). Budget `all`:

| Seed | L0 error on known repeats | Error without L0 | Labeller error | Risk with L0 | Risk without | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 0.1012 | 0.3183 | 0.0661 | 0.0987 | 0.1559 | fail |
| 1 | 0.0397 | 0.2749 | 0.0426 | 0.0621 | 0.1560 | pass |
| 2 | 0.0285 | 0.3190 | 0.0313 | 0.0652 | 0.1111 | pass |
| 3 | 0.0582 | 0.2525 | 0.0419 | 0.0641 | 0.1164 | fail |
| 4 | 0.0726 | 0.3157 | 0.0387 | 0.0636 | 0.1485 | fail |

**H7 fails.** L0 lowered error and risk in every seed, but in 3 of 5 seeds its error on known repeats stayed above the labellers' own. On the control stream without repeat traffic L0 changed no prediction in any seed. At budget 10 (no bar) no repeat has a trusted label in any seed, so risk equals the run without memory. The near-memory clause of H7 was not evaluated: the committed shards carry no claim text.

**H9** (routing disagreements by the "was the evidence shown?" answer, stand-in for L3, all labels, budget `all`): routed risk 0.1615 against 0.1807 unrouted, difference 0.0193, 95% CI [0.0004, 0.0487] over 55 pairs. **H9 passes**, narrowly: the lower bound is barely above zero, and routed training used 20782 rows against 24085. At equal label counts the effect does not show: n=50 difference 0.0009 [-0.0024, 0.0038], n=100 -0.0024 [-0.0065, 0.0003], n=200 -0.0026 [-0.0065, -0.000001] (unrouted slightly lower). The stand-in is not the L3 recipe of S7, which has to measure this again.

The same run reproduced `linux-s5.json`, `linux-checks-s5.json` and the v2 rerun.

## S5b review rerun

The review found that the first run's `l0` arm read each trusted label, posterior and vote list as they stood at the end of the run, so a repeat on day 3 could use a correction made on day 9. The rerun gives a repeat only what was known at the end of the day before it arrived, and counts the two-person rule over all trusted items of the pair, as the store now does. Plan, stopping rule and the descriptive `gated` row: prereg addendum "S5b review rerun", committed in 84e9165 before the run. H9's code did not change.

Run 49702444165 (`learnsim-linux`, pull request 64, commit 84e9165). File: `linux-s5b.json`. Same command as above. Run 49703959384 (commit d322159) reproduced it: its `linux-s5b.json` equals this file apart from `provenance`.

**H7**, budget `all`:

| Seed | L0 error on known repeats | Error without L0 | Labeller error | Risk with L0 | Risk without | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 0.1671 | 0.3259 | 0.0661 | 0.1191 | 0.1559 | fail |
| 1 | 0.0916 | 0.2832 | 0.0426 | 0.0721 | 0.1560 | fail |
| 2 | 0.0615 | 0.3077 | 0.0313 | 0.0858 | 0.1111 | fail |
| 3 | 0.1288 | 0.2625 | 0.0419 | 0.0927 | 0.1164 | fail |
| 4 | 0.1391 | 0.3132 | 0.0387 | 0.0696 | 0.1485 | fail |

**H7 fails in all 5 seeds** (the first run's 2 passing seeds came from the look-ahead). Without the look-ahead L0's error on known repeats is 2.0 to 3.6 times the labellers' error rate. L0 still lowers error on known repeats (by 0.13 to 0.25) and false-support risk (by 0.02 to 0.08) in every seed, and it changed no prediction on the streams without repeats. Budget 10 is unchanged: no repeat has a trusted label in any seed. The near-memory clause stays unevaluated (design 6.9).

**Gated L0** (descriptive, no bar): the shipped serving gate saw 11 to 15 audited flips per seed. It opened on day 7 in seeds 0 and 2 and on day 6 in seed 1; it never opened in seeds 3 and 4. Each stream's arrivals end on day 6 (about 1,250 arrivals at 200 a day), so the gate opened on the last arrival day or after it. It served 8 remembered verdicts in seed 1 (error on known repeats 0.2807 against 0.2832 without memory, risk 0.1555 against 0.1560) and none in the other seeds. On this traffic the gate keeps served verdicts almost exactly as they were. learn-sim does not double the audit draw of remembered arrivals, so a deployment's gate would see about twice as many flips.

**H9** is unchanged, as expected: routed risk 0.1615 against 0.1807, difference 0.0193, 95% CI [0.0004, 0.0487]; equal-count checkpoints as in the first run. **H9 passes narrowly** on the stand-in learner.

The same run reproduced `linux-s5.json` and `linux-checks-s5.json` byte for byte, and the v2 rerun apart from its provenance block.

## S6: the L2 re-ranker on synthetic retrieval

Run 49765726847 (`learnsim-linux`, pull request 65, commit cfdd418), rules from the prereg addendum "the L2 arm (S6)", committed before the run. That run's file is kept as `linux-l2-first.json`. The review rerun (run 49773916581, commit 75de7b8, prereg addendum "S6 review rerun") is `linux-l2.json`; it changed only the replay pass counts, as the addendum predicted (below).

```
lumen-lab learnsim l2 --seeds 0 1 2 3 4 --out ../benchmarks/results/learnsim/linux-l2.json
```

**This run says nothing about real retrieval quality.** The shards hold no text, so the 8 candidates per claim are drawn with a signal planted in two features that today's simulated order does not use. A re-ranker that fits them must do better than `none`; the run checks that the mechanism finds the signal, and that the gates and the exploration rules behave.

**Checks.** L1 holds: `noexplore` fits exactly the weights of `explicit` in every collection and seed, so clicks without exploration are not used. L2 holds by rule: the noise floor 0.055 is above alpha 0.05, G3 refuses every candidate, and what is served is `none`. No accuracy gain reaches a user in this version.

**Candidates, not served** (eval slice, pooled over 5 seeds):

| Arm | Evidence in context (recall at 4) | False-support risk | Supported released | Wrong among them |
| --- | --- | --- | --- | --- |
| `none` (served) | 0.855 (4977 of 5818) | 0.139 | 3182 | 441 |
| `explicit` | 0.941 (5476) | 0.128 | 3444 | 441 |
| `explore` | 0.918 (5341) | 0.131 | 3371 | 441 |
| `noexplore` | 0.941 (5476) | 0.128 | 3444 | 441 |

- The wrong count is 441 in every arm, because the stand-in checker cannot turn an unsupported claim into a supported one. The lower risk is only the larger denominator. This run cannot show that a re-ranker does not raise false support.
- **Clicks made it worse here.** `explore` finds less evidence than `explicit` in all 5 seeds (0.908 to 0.934 against 0.929 to 0.948), and its pooled risk is higher (0.131 against 0.128). Exploration is the only way implicit signals reach the re-ranker, and in this run they hurt. The cause was not measured; the propensities at positions 3 and 4 came out above the true values (below), which leaves part of the position bias in the click weights, and clicks on chunks without evidence add noise. Exploration stays off by default.
- The false-support risk of the recorded verdicts alone is far above alpha in every arm, so G3 would refuse these candidates with a noise floor of zero too, on these labels.
- **Replay gate:** first run, at p below 0.05: `explicit` passed in 22 of 55 collection-seeds (recall did not drop in 53), `explore` in 22 (did not drop in 45). Review rerun, at p below 0.025 (delta split between the replay test and G3, design section 7): 17 of 55 for each arm; every other field of the file (recall, risk, propensities, check L1) is identical to the first run. `explicit` fitted nonzero weights in 52 of 55, `explore` in 55.
- **Replay here is easier than in a deployment.** learn-sim marks a supported claim's evidence chunk relevant even when it was outside the context, so a candidate can win a pair by bringing it in. In a deployment evidence is only confirmed on chunks that were in the context, so the champion already has nearly all of it within the context size and replay rarely passes (design 6.10, "What the gates cannot do yet").
- **Propensities:** mean estimates 1.00, 0.50, 0.36, 0.27 for positions 1 to 4 against the true 1, 0.50, 0.33, 0.25.

The same run reproduced `linux-s5.json`, `linux-checks-s5.json` and `linux-s5b.json` apart from their provenance blocks; the review rerun reproduced them byte for byte.

## S7: H2, H3, H5, H9 and PM-6 with the real adapter learner

Run 49890512010 (`learnsim-linux`, job `s7`, commit 7fe9912), rules from the prereg addendum "the L3 arm (S7)", committed before the run. The job reads the claim and document text of the pinned AggreFact dev split and commits none of it. The files are `linux-s7.json` (`head`, seeds 0 to 4), `linux-s7-bitfit-first.json` and `linux-s7-lora-first.json` (seed 0, PM-6 only):

```
lumen-lab learnsim s7 --mode head --seeds 0 1 2 3 4 --base base --out ../benchmarks/results/learnsim/linux-s7.json
```

**H2, H3 and H5 fail. H9 passes.**

### H2: the adapter arm against the cut arm (fails)

| Arm | Mean eval BAcc |
| --- | --- |
| `none` and `l1-recorded` (the shipped verdicts) | 69.11 |
| `l1-base` (untrained fp32 base with learned cuts) | 58.75 |
| `l3` (trained head) | 56.05 |
| `l1+l3` | 56.13 |

`l1+l3` is 2.62 points below `l1-base` and 12.98 below `l1-recorded`. Trusted labels per seed: 4256 to 4986.

### H3: labels needed to reach the target (fails)

The target is 59.79.

| Trusted labels per collection | 100 | 250 | 500 | 1000 | all |
| --- | --- | --- | --- | --- | --- |
| active with audit | 55.73 | 56.38 | 54.86 | 54.16 | 54.51 |
| random | 58.13 | 61.19 | 61.90 | 59.60 | 60.79 |

Active sampling never reaches the target; random reaches it at 250. Audit coverage of the risk estimate is 0.952 (audit only) and 0.94 (active inference).

### H5: release risk at the 0.05 cap (fails)

54 of 55 collection-seeds exceed 0.05 with `l1+l3` (largest 0.87). The shipped verdicts (`l1-recorded`) also exceed it in 43 of 55 (largest 0.58), so the cap is not met before any adapter. Mean BAcc: `l1+l3` 57.53, `l1-base` 58.76, `l1-recorded` 69.11.

### H9: error routing with the real learner (passes)

Routing drops 20% of premises and trains on 19510 rows instead of 23081.

| Labels | Routed risk | Unrouted risk | Difference | 95% interval |
| --- | --- | --- | --- | --- |
| 500 | 0.316 | 0.338 | 0.022 | 0.008 to 0.035 |
| 1000 | 0.310 | 0.324 | 0.014 | -0.012 to 0.043 |
| 2000 | 0.314 | 0.330 | 0.016 | 0.009 to 0.023 |
| all | 0.323 | 0.342 | 0.019 | 0.009 to 0.030 |

### PM-6: labels before the adapter is significantly better (McNemar, p < 0.025)

| Mode | Seeds | First pass against the untrained base | First pass against the recorded verdicts |
| --- | --- | --- | --- |
| `head` | 0 to 4 | 100, 250, 100, 100, 100 (seed 0 fails again at 500) | 4256, 4834, 250, 500, 2000 (seeds 0 and 1 only with all labels) |
| BitFit | 0 | 500 | 2000 |
| LoRA | 0 | 500 | 1000 |

McNemar counts accuracy on the holdout, which can rise while balanced accuracy falls, as in H2. A head that answers "supported" more often would do that; this reading was not tested.

### Memory and reruns

The budget is 2.0 GB per process. `head` peaked at 1.75e9 bytes and meets it. **BitFit and LoRA miss it** in every run:

| Run, commit | What changed | BitFit peak | LoRA peak |
| --- | --- | --- | --- |
| 49890512010, 7fe9912 | one process | 2.96e9 | 2.96e9 |
| 49903503211, 38f4834 | one process per checkpoint | 2.48e9 | 2.61e9 |
| 49919145318, 0ad3753 | scoring apart from training | 2.51e9 | 2.46e9 |
| 49939024110, cd580a7 | `MALLOC_MMAP_THRESHOLD_=131072` | 2.30e9 | 2.28e9 |

All reruns reproduced the first results exactly (`linux-s7-bitfit.json` and `linux-s7-lora.json` are the last). PM-4 measured 1.64e9 and 1.69e9 for the same trainer on synthetic rows of one length, so training on real text needs more memory than PM-4 shows.

### Limits

- No rehearsal pack or Fisher file: the arms train on trusted labels only, without replay or the penalty.
- The premise is the 180-word window of the document that shares most words with the claim, not the served retrieval.
- The same run reproduced `linux-l2.json`, `linux-s5.json`, `linux-s5b.json` and `linux-v2-rerun.json` apart from provenance. `linux-checks.json` differs in V5 (-0.014, committed -0.33): the committed file predates the S5 review, whose value is in the tables above.
