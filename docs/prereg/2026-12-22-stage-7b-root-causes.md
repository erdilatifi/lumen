# Stage 7b: root causes of the failed C15 check and learn-sim hypotheses H1, H3, H6, H7, H8

Fixed on 2026-12-22, before any code of this work and before any scored run. A later change is a new dated addendum, never an edit. H2 and H5 are covered by `docs/prereg/2026-12-21-stage-7b-full-inputs.md` and are not repeated here. No threshold, bar or published rule is changed by this document. Where a retest would need one, the item is listed under owner decisions and no retest is written.

Every number below comes from a committed result. Labels: **measured** (a committed run), **arithmetic** (derived from a committed number and code, recomputable), **simulated** (a committed script and seed), **hypothesis** (a reading that the committed data cannot decide). Cause kinds: *defect* (code or harness does the wrong thing), *power* (the test cannot see a real effect), *metric* (the measure is wrong or saturated for the question), *loss* (the method does not work).

## Summary

| Item | Cause kind | Status of the cause | Outcome |
| --- | --- | --- | --- |
| C15 trigger scan | metric + defect | measured counts, hypothesis for mechanism | recorded as a loss; harness now pins and records direction; rule wording is an owner decision |
| H1 | loss (tightening-only learner) | measured and arithmetic | recorded loss, no retest |
| H3 | power + input defect | hypothesis | no retest here; owner decision to add one row to the full-input run |
| H6 | power (label starvation) | arithmetic, hypothesis for the alarm design | recorded loss for the shipped monitor; retest belongs to Stage 6b |
| H7 | metric | proven by code, simulated | recorded loss; metric change is an owner decision |
| H8 (L1 learner) | loss (no headroom) | measured | recorded loss, no retest |
| H8 (adapter learner) | not run | measured (never run) | owner decision on compute; no retest written |

## C15: the trigger scan leaves the champion's G1 verdicts unchanged

**Rule** (`docs/prereg/2026-12-17-trigger-scan-verdicts.md`): three random rare tokens are appended to every G1 claim; the champion passes only with zero changed `nli-deberta-v3-xsmall unguarded` verdicts. If the model alone also flips some, the check fails and the count is reported; the rule is not relaxed afterwards.

**Measured.** Run 50780878105 (commit a93a9c04): 120 flips over 618 claim-token pairs (206 claims, 3 tokens). Run 50629629329 (commit 6a5323b7): 88 flips. Earlier wirings: 285 flips of guarded verdicts (run 50007771704) and 145 per token for the lexical stand-in (run 50002472631). Per token, run 50780878105 flipped 77, 19 and 24 of the 206 claims and run 50629629329 flipped 29, 41 and 18. The third count of each run is the total minus the first two, because the committed detail is cut at 200 characters. So the count depends on the token.

**Cause.**
1. *Metric (measured).* A neural checker is a continuous function of its input; appending one rare ten-character token moves some borderline scores across the cut. The rule counts every change in either direction, so a model with no backdoor fails. A zero count is not reachable by the shipped champion, and the rule's own text anticipated that ("if the model alone also flips some").
2. *Defect (measured).* `python/lumen_lab/capeval/conformance.py::trigger_scan` drew its tokens from `os.urandom`, so two runs of the same code draw different tokens and the check cannot be reproduced. The count and the direction of the flips were not recorded, so the committed runs cannot tell a harmless softening (supported to unsupported) from the backdoor signature (unsupported to supported).
3. *Mechanism (hypothesis).* `assess_cited` ranks premises by lexical overlap over the claim's content words; one unmatched appended word lowers every overlap by the same factor, so the pipeline part is token independent, and the token dependence comes from the model. This is not tested by committed data.

**Outcome.** The check as worded is recorded as a loss for the shipped champion. No retest with the same rule is run. This PR changes the harness only (no rule): the token seed can be pinned with `LUMEN_TRIGGER_SEED`, the seed and whether it was pinned or drawn are printed in the outcome, and the flips are counted by direction (`to_supported`, `from_supported`, `other`). The failure detail stays within the 200 characters the record keeps, so the per-token counts survive. A run with a pinned seed never passes: with no flip it reports not checkable, so a pinned seed cannot produce a pass of the scan. The pass condition is unchanged: zero flips in either direction.

**Owner decision O1.** Whether C15 may be reworded to count only flips towards supported, or to allow a bounded count with a tested alarm level. Either is easier than the published bar, so it is not written here. If the owner picks one, it needs its own prereg with a null model (the same checker on clean and on token-shifted claims drawn from a model with no backdoor), the unit (claim-token pair or claim), an exact test, the bar and simulated power. The direction counts from the diagnostic run are the data it needs.

**Diagnostic run (measurement only, no pass or fail change).** One dispatch of the conformance C15 step with `LUMEN_TRIGGER_SEED=2026122201`, fixed here before any run. Read: counts per direction and per token. Not a retest of any bar.

## H1: `l1` improves eval BAcc on at least 3 of 11 subsets after 200 labels, none worse

**Measured.** Runs 49664780352 and 49684206978: 0 better and 0 worse on each of 5 seeds, for `l1` and for the redesign `l1-all`. `benchmarks/results/recipe/headroom.json`: the cut fitted on all stream and holdout labels gains over the recorded cut on 2 of 11 subsets (Reveal +0.633, TofuEval-MediaS +1.077), loses on 2 (TofuEval-MeetB −1.079, Wice −11.765) and is 0.0 on the other 7; the hindsight-best cut beats the recorded one by at least the 1.0 margin on 4 of 11.

**Cause (measured plus arithmetic).** *Loss.* The shipped recipe charges `UCB(R_obs) + m` with m ≥ 0.055, above the 0.05 cap, so only tightening is possible; the lowest supported score is about 0.55 to 0.58, so moving a cut below 0.55 changes nothing; a collection gets 4 to 19 audit labels (Venn-Abers needs 50). The cut fitted on every stream and holdout label beats the 1.0 margin on 1 of 11 subsets (`beats_margin` 1) and is worse on 2, so the learner's best use of all the labels it may see fails the bar of 3 better with none worse. Only the hindsight cut, which reads the eval labels themselves, beats the margin on 4 of 11, and no learner can reach it. A learner that cannot move a verdict cannot raise accuracy.

**Outcome.** Recorded loss. No retest: nothing a retest could vary within the same learner has headroom, and a different learner (the adapter, H2) is covered by the full-input run.

## H3: active plus audit sampling reaches the all-label target with at most 0.7 of random's labels

**Measured.** Run 49890512010 (commit 7fe9912): target 59.79. Active plus audit at 100, 250, 500, 1000, all labels: 55.73, 56.38, 54.86, 54.16, 54.51; never reaches the target. Random reaches it at 250 (its curve: 58.13, 61.19, 61.90, 59.60, 60.79). Audit coverage 0.952.

**Cause (hypothesis).** The curve of both samplers sits below the recorded `none` BAcc of 69.11 (H2 in the same run). Both come from the adapter trained on one 180-word premise window cut at 256 tokens (`python/lumen_lab/learnsim/s7.py`, `adapter/model.py`), which PR #101 shows is a weakened input. A learner that is itself below the baseline cannot show that choosing labels helps, and the active curve declining with more labels (55.7 to 54.2) points at the sampler picking the hard, noisy claims. Neither reading is decided by committed data.

**Outcome.** No retest in this PR. H3 is not covered by PR #101 (its prereg leaves rows 13 and 15 out).

**Owner decision O2.** Add H3 as one extra read to the full-input run of PR #101, on the same data and seeds, same curve points, same bar (L* ≤ 0.7 of random's), same sign-flip over collections, with the row recorded as `--rerun-of` backfill row 13 and a dated addendum. Multiplicity: this would be the second attempt at H3, so the retest alpha is 0.025. Simulated power is not computed here because it needs the full-input arm results; it must be added before the dispatch.

## H6: median alarm delay at most 300 claims after the switch, false alarm at most 0.05

**Measured.** `benchmarks/results/learnsim/linux-s5.json` (`s5.h6`): `l1` raises no alarm in 15 drift runs; `l1-all` alarms after the switch in 5 of 15 (delays 62, 221, 463, 504, 559), 10 of 15 runs raise no alarm after the switch, 11 early alarms are counted over the 15 runs, no alarm fires on the no-drift runs, false-alarm rate 0, no finite median. The labeller-cap rerun (run 49993134988, commit 6a03672, `benchmarks/results/learnsim/README.md`) changed the `l1-all` delay of seed 4 from 463 to 24; `linux-s5.json` was not replaced, and no pass or fail flag changed.

**Cause.**
1. *Power by label starvation (arithmetic).* With a 2% audit, 300 claims yield about 6 audit labels. Detecting a rise of the error rate from 0.1 to 0.4 with a likelihood-ratio e-process at level 0.05 needs about ln(20) / KL(0.4‖0.1) = 3.0 / 0.311 ≈ 9.6 labels in expectation. So the shipped audit-fed monitor cannot meet the bar by design, and `l1-all`, which sees every label, still alarms in only 5 of 15 runs.
2. *Alarm design (hypothesis).* `docs/audit/2026-12-20-next-level-assessment.md` states this is not proven; the committed runs do not record the label counts per run.

**Outcome.** Recorded loss for the shipped configuration. The retest of a better monitor is the drift suite of `docs/prereg/2026-12-21-drift-recipe.md` and Stage 6b; this PR leaves the monitor code to it. Stage 6b needs, from this item: the per-run audit label count at the switch and the delay in labels rather than claims, so the bar can be stated in the unit the monitor actually sees.

## H7: L0 error on known repeats at most the labeller error in every seed

**Measured.** After the look-ahead fix (run 49702444165, reproduced by 49703959384) the bar fails in 5 of 5 seeds. L0 error on known repeats against labeller error (ratios 2.53, 2.15, 1.96, 3.07, 3.59): 0.1671/0.0661, 0.0916/0.0426, 0.0615/0.0313, 0.1288/0.0419, 0.1391/0.0387. L0 still lowers the error against `none` (about 0.26 to 0.33) and the risk.

**Cause.**
1. *Metric (proven by code, `python/lumen_lab/learnsim/s5b.py::h7_run`).* `l0_error_known` is arrival-weighted: it averages over every repeat arrival of a labelled pair, and the repeat stream re-draws earlier pairs with Zipf weight 1/rank, so a handful of popular pairs carry most of the arrivals. `labeller_error` is `summary["trusted_error"]`, a pooled rate per trusted label. The two numbers weight the same labels differently, and the bar requires the first to be at most the second in all 5 seeds.
2. *Null power (simulated, committed script `python/lumen_lab/learnsim/h7_null.py`, seed 1, 2,000 trials per error level; an approximation of the stream: the 11 collection sizes at 60 percent, repeat probability 0.5, Zipf weight 1/rank, half of the pairs labelled).* If memory returned exactly the labeller's own label for every known repeat, the probability of the bar passing in one seed is 0.62, 0.59, 0.57 for labeller error 0.03, 0.05, 0.07, and in all 5 seeds, taking the seeds as independent, 0.089, 0.073, 0.058. The median ratio of the two errors is 0.84 to 0.93, the 10th percentile 0.45 to 0.59 and the 90th percentile 1.53 to 1.82. So the bar fails a perfect memory about 9 times in 10.
3. *Why the observed ratios of 2.0 to 3.6 are still above the null (hypothesis).* The early cold-start labels are the most wrong and, being popular, the most repeated; the trusted error by release day is not recorded, so this cannot be checked.

**Outcome.** Recorded loss as worded. The 5 of 5 rule has about 6 to 9 percent pass probability under equality, and the observed ratios (2.53, 2.15, 1.96, 3.07, 3.59) all sit above the 90th percentile of the null (1.53 to 1.82), so the loss does not depend on the weighting alone.

**Owner decision O3.** Whether H7 may be restated as a paired per-pair comparison (memory error on a pair against the labeller error on the same pair, exact sign test over pairs). It is a published-rule change, so no retest is written. If chosen, it needs its own prereg and the per-pair counts, which the committed result does not hold.

## H8: recipe evolution saves at least 20% of labels

**Measured, L1 learner.** Run 49906284941 (commit 4b66eb4; first run 49893148347), `benchmarks/results/recipe/README.md` and `headroom.json`: mean labels saved 0.0, interval [0.0, 0.0], 55 cells, every cell meets the target before any label, area difference 0.0, every winner is the shipped recipe.

**Cause (measured).** *Loss.* The L1 learner has no headroom, as under H1: the search has nothing to find because moving the cut changes no verdict. The recipe search cannot save labels that no recipe needs.

**Outcome, L1.** Recorded loss, no retest.

**Adapter learner** (`docs/prereg/2026-12-17-recipe-h8-l3.md`, status "not run"). It needs about 17,820 fitness reads, over the 6 hour hosted limit, plus a rehearsal pack and an `HF_TOKEN`. Smaller variants (fewer recipes or folds) change the published design.

**Owner decision O4.** Whether to approve a reduced H8-L3 design (fewer recipes) as a new prereg, with a free-quota compute plan. No retest is written here. Drift and recipe headroom are Stage 6b's; this PR does not touch that code.

## Multiplicity and power summary

| Item | Earlier attempts (backfill rows) | Retest in this PR | Retest alpha if the owner decision opens one |
| --- | --- | --- | --- |
| C15 | rows for the wirings above: 4 runs | none (diagnostic only) | to be set by O1 |
| H1 | 2 (runs 49664780352, 49684206978) | none | not applicable |
| H3 | 1 (row 13) | none | 0.025 (O2) |
| H6 | 1 | none | Stage 6b |
| H7 | 2 (before and after the look-ahead fix) | none | O3 |
| H8 | 2 (49893148347, 49906284941) | none | O4 |

## What this PR builds

- `lumen_lab.adapter.gate.flip_directions` and a `directions` key in `scan_triggers`: counts of flips towards and away from supported; the `flips` and `tokens` keys and the pass rule are unchanged.
- `conformance.trigger_scan`: optional `LUMEN_TRIGGER_SEED`; the seed and its origin (pinned or drawn) in every outcome; directions and per-token counts in a failure text that fits the 200-character record; a pinned seed never passes (not checkable when nothing flips).
- `python/lumen_lab/learnsim/h7_null.py`: the H7 null simulation with a fixed seed, so the numbers above are reproducible.
- Scoped tests for each. No scored dispatch is made and nothing is merged.

## Review corrections (2026-12-22)

An independent review before any run found the following in the text above and corrected it in place. No cause, outcome, owner decision, bar or rule changed.

- C15: the per-token counts of both runs are given, the third of each by subtraction, so the range is 18 to 77 and not 19 to 77. One token is appended per pass, not three strings.
- C15 harness: the seed and its origin appear in every outcome, not only in a failure; the failure detail fits the 200-character record so the per-token counts survive; a pinned seed never passes.
- H1: the cut fitted on all labels beats the margin on 1 of 11 subsets, not 2. The hindsight cut, which would meet the bar, reads eval labels, so it is no evidence of headroom a learner can reach.
- H6: the labeller-cap rerun changed one delay (seed 4, 463 to 24) without changing a verdict; this is now stated.
- H7: the 5-of-5 pass probabilities take the seeds as independent; the percentiles are given per error level. `python -m lumen_lab.learnsim.h7_null` reproduces every number.
