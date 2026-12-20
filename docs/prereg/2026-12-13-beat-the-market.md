# Pre-registration: beat-the-market stages B0 to B11

Written on 2026-12-13, before any run of these stages. Plan: `docs/plans/2026-12-beat-the-market.md`. A stage session may tighten a rule here before its run, in a dated addendum at the end of this file. It may not loosen one. Loosening needs the owner's written decision and a fresh sample or a fresh split.

## Common rules

- **Splits.** LLM-AggreFact dev is split by claim id: dev-A (fit) and dev-B (measure), the halves stages 5 and 6 used. The test split is read only in B10 and B11, once per final candidate, at seed 0. Every read is appended to `benchmarks/aggrefact/reads.jsonl`. RAGTruth QA reads use the fit split and are logged in `benchmarks/reference/ragtruth-qa.reads.jsonl`.
- **Paired intervals.** 95% paired bootstrap over claims, 2,000 resamples, seed 0.
- **Reference points on dev,** in Lumen's harness (`benchmarks/results/aggrefact-2026-12-08-checkers-dev.md`, margins replayed): shipped default 65.8, HHEM-2.1-Open 69.5, MiniCheck-RoBERTa-L 70.6. Their test scores are 2.4 and 2.6 points higher, which is why the dev bars below sit about 2.5 points under the test targets.
- **Floors that hold for every model or rule that passes:**
  - swaps: at least 101 of 106 caught (`verify-speed`);
  - human-label agreement on `claims-human-adjudicated.jsonl`: at least 94 of 100;
  - RAGTruth QA fit risk among answers released as supported: at most 0.05.
- **Latency** is p50 and p95 per claim on the AggreFact dev claims, in the `aggrefact` workflow, on 4-core GitHub runners. **RAM** is the peak resident set of the checker process.

## P-B0, licences

A source is usable only if its own licence text allows commercial use and names or links its data. A teacher's outputs are usable only if its licence, and the licences in its `NOTICE` file, allow training another model on them. Each verdict cites a URL and the date it was read. The stage passes if the cleared documents can supply at least 20,000 generated items without using any source of the 11 AggreFact subsets. Otherwise the orchestrator stops and tells the owner.

## P-B1, latency ladder

This stage only measures. Results are recorded for each size and thread count. They are used as follows:

- **Fast tier size:** the largest whose p50 is at or below 0.20 s and whose p95 is at or below 1.70 s.
- **Accurate tier sizes:** every size whose p50 is at or below 0.73 s and whose p95 is at or below 6.78 s.
- **Fallback:** if no size other than xsmall meets the fast bound, the fast tier stays xsmall-sized. If none meets the accurate bound, the plan's fallback speed target (faster than MiniCheck-Flan-T5-L on both p50 and p95) applies, and the owner is told before B4.

## P-B2, distillation probe

Research only; nothing ships.

- **Teacher check.** On 300 AggreFact dev claims drawn with seed 4, Decido-1's balanced accuracy must have a 95% interval that contains 78.5. Otherwise the run uses what Decido-1 actually scores, and the owner is told before any labelling.
- **Runs.** Arms T and G, small, base and large, two seeds each. The dev-B score is the mean of the seeds.
- **Recorded:** the dev-B average balanced accuracy and AUROC of each run, and the loss at 3% and 6% flipped labels for arm G at base size.
- **Recipe for B4:**
  - arm T is chosen if its base run beats arm G's by at least 1.0 point on dev-B and the paired interval excludes zero;
  - arm G is chosen if it beats arm T by the same margin;
  - otherwise both are mixed.
  
  This choice applies to research models only. Shipped models use arm G only, by the owner's decision recorded below.
- **Noise tolerance for B3:** the largest flip rate, 3% or 6%, whose loss is under 0.5 points. If both lose 0.5 points or more, the tolerance is 2%.
- **Warning to the owner:** if the best base run is under 68.0 on dev-B.

## P-B3, clean data

- **Sample.** 200 items, drawn after generation is complete with seed 2. Stratified: 80 positives and 120 negatives spread evenly over the negative families.
- **Labelling.** Labelled blind (labels hidden) by a person other than the building session.
- **Pass:** the one-sided 95% Clopper-Pearson upper bound of the wrong-label rate is at or below the B2 tolerance (2% without B2), and no family has more than 2 wrong items.
- **Redesign.** One redesign is allowed. It is re-checked on a fresh sample of 200 drawn with seed 3.

## P-B4, teacher and students

All scores are on dev-B. Each pass also requires every floor in the common rules.

- **Teacher:** passes at an average balanced accuracy of at least 74.0 with an AUROC of at least 0.80.
- **Accurate student:** passes at an average balanced accuracy of at least 73.0 and an AUROC of at least 0.79, with no subset more than 3 points below the shipped default. It must meet P-B1's accurate latency bounds.
- **Fast student:** passes at an average balanced accuracy of at least 69.5, with p50 at or below 0.20 s and p95 at or below 1.70 s.
- **Second data round:** allowed once, only if the error audit attributes at least 40% of the 100 sampled errors to one family. After it, each model is judged again by the same rule.

## P-B5, evidence alignment

- **Rule.** A variant replaces closest-3 for a tier if it gains at least 0.5 points of average balanced accuracy on dev-B, the paired interval of the gain excludes zero, and the tier's latency bounds and swap floor still hold.
- **Tie-break.** When several variants pass, the one with the lowest p50 is kept.

## P-B6, aggregation over a claim's sentences

- **Fit.** The rule is fitted on dev-A.
- **Pass on dev-B:** a gain of at least 0.5 points, an interval that excludes zero, and AggreFact-CNN not below today's rule. The gain is taken against a control that gives multi-sentence claims their own threshold, as stage 3's control did.
- **Atoms.** The atom retry is judged by stage 3's own rule.

## P-B7, calibration and the combiner

- **Margin.** For each tier, the margin is the one with the best dev score whose RAGTruth fit risk is at most 0.05, under the M57 rule.
- **Combiner.** The combiner ships only if all of these hold:
  - in leave-one-subset-out, the average gain is at least 0.5 points, with no subset below -2 points;
  - the Rust port reproduces the harness's verdicts on at least 99% of dev-B claims;
  - the floors hold.

## P-B8, cascade and speed

- **Band.** The band is fitted on dev-A and measured on dev-B.
- **Pass:**
  - at most 40% of claims escalate;
  - the cascade keeps at least 98% of the accurate tier's dev-B gain over the fast tier;
  - its p50 is at or below 0.20 s, its p95 at or below 6.78 s and its peak RAM at or below 2.0 GB;
  - the floors hold.

## P-B9, shipping

No test read. Pass when, for every preset, these all pass on the release candidate build:

- `verify-speed`;
- swaps;
- the human-label check;
- `check-claims`;
- `check-readme`;
- a parity check of each INT8 model against its checkpoint (Spearman at least 0.99, largest score gap at most 0.03 on 136 pairs).

## P-B10, final test reads

Each tier is read once on test, at seed 0, paired with the M50 runs. HHEM and MiniCheck are timed again in the same workflow run.

| Tier | Average balanced accuracy | p50 s | p95 s | Peak RAM | Also |
| --- | ---: | ---: | ---: | ---: | --- |
| Fast | ≥ 72.0 | ≤ 0.20 | ≤ 1.70 | ≤ 1.0 GB | its paired difference against HHEM-2.1-Open has a lower bound above zero, or the tier is reported as tying HHEM |
| Accurate | ≥ 75.6 | ≤ 0.73 | ≤ 6.78 | ≤ 2.0 GB | paired difference against MiniCheck-Flan-T5-L has a lower bound above zero |
| Cascade | ≥ 75.6 | ≤ 0.20 | ≤ 6.78 | ≤ 2.0 GB | same as accurate |

A missed target is reported as missed, with its figure. The test split is not read again for that tier.

## P-B11, judge tier (required since 2026-12-13)

- **Judge choice.** Picked on dev-A only. Each candidate's prompt is fixed before its run.
- **Dev pass, on dev-B:**
  - the cascade with the judge reaches at least 77.1. That is 79.6 minus the 2.5-point gap between dev and test seen for encoders in this harness; GauntletScore's own dev and test agreed within 1 point, so the gap is uncertain and the test read decides;
  - at most 50% of claims escalate;
  - the local p50 stays at or below 0.20 s;
  - the floors hold;
  - the cost per 1,000 claims is reported.
- **Test.** One read of the full test split (29,320 claims) follows only if dev passes. Report:
  - the average;
  - the per-subset scores;
  - the paired difference, with its interval, against GauntletScore's hosted and Sovereign per-claim verdicts, after checking that the claim ids and the dataset hash match;
  - the cost and the hosted dependency.

  The figure is never reported as a local result.

## P-B12, GPU tier

- **Dev pass, on dev-B:**
  - average balanced accuracy of at least 77.1, under the same caveat as P-B11;
  - VRAM at or below 16 GB;
  - p50 per claim on a Kaggle T4 reported, with the GPU-seconds per claim below 1.0;
  - no training data outside ADR 0022's cleared rows;
  - the floors hold.
- **Test.** One full-split test read follows only if dev passes. It is reported in the same way as P-B11.
## Addendum, 2026-12-13: owner decision on B2

The owner approved B2 in this session's chat ("Yes, allow B2"). Stage B2 may train research models on MiniCheck's public C2D and D2C data (MIT on its card), together with SNLI and MultiNLI, to measure the size ceiling and the noise tolerance under P-B2. ANLI stays excluded. The conditions in the plan's B2 section are unchanged: checkpoints are kept in a private store, read only by the `aggrefact` workflow on dev, never published or shipped, and deleted after B4. P-B3 uses the tolerance that B2 measures.

## Addendum, 2026-12-13: B2 moved from MiniCheck's data to Decido-1

Written the same day, before any run. The owner said MiniCheck was not the highest checker and asked to train on better ones. The B2 approval above was given for MiniCheck's data; its scope now covers Decido-1 instead (78.5 on the leaderboard, Apache-2.0 weights). Decido-1 is used as a teacher for research models, and the commercially licensed sources its `NOTICE` lists are used as gold data. MiniCheck's data is no longer used. ANLI stays excluded as training data. Decido-1 itself was trained on ANLI, so whether its labels may reach a shipped model is left to the owner in B0. P-B2 above replaces the earlier ceiling-probe rule; no B2 run had been made.

## Addendum, 2026-12-13: when the Decido-1 licence question is decided

The owner chose to decide whether shipped models may learn from Decido-1's labels after B2's results are in, not in B0. B2 runs both arms regardless. B4 does not start until the owner has decided. If the answer is no, B4 uses arm G's recipe only, whatever P-B2 picks.

## Addendum, 2026-12-13: Decido-1's labels stay out of shipped models

The owner decided, the same day and before any run, that shipped models never learn from Decido-1's labels, because Decido-1 was trained on ANLI (CC BY-NC 4.0). The earlier addendum, which deferred this question until after B2, is replaced by this one. B2 still runs both arms. Arm T is only a measurement of what a strong teacher would add. B4's teacher and students are trained on arm G and B3 data with gold labels, whatever P-B2 picks. If arm T beats arm G by at least 1.0 point on dev-B, the gap is reported to the owner as a reason for a second data round in B3 or B4. This would be reopened only if Decido gives a written position, or publishes a build trained without ANLI.

## Addendum, 2026-12-13: arm G after B0, WANLI held out

Written after B0 and before any B2 run. B0 cleared VitaminC (CC BY-SA 3.0) and Open-Jev (CC0, without its `customer-control` records). It excluded the tasksource commercial rows (they include RAGTruth, WiCE and DocNLI) and DocNLI (it contains ANLI). WANLI is CC BY 4.0, but it was generated with GPT-3 in November 2021, and OpenAI's terms of that date could not be read: the archive host is not reachable from this machine's tools. Until someone reads them, WANLI and Open-Jev's WANLI rows are left out of arm G. That keeps the rule that shipped data must be clear. Arm G is therefore SNLI, MultiNLI, VitaminC and Open-Jev without its WANLI and `customer-control` rows. Adding WANLI back needs a reading of the 2021 terms recorded in ADR 0022 and a new addendum written before the run that uses it. B3's document filter (WiCE titles and an 8-word overlap check against AggreFact dev and test text) is logged in `reads.jsonl` as B0 specifies.

## Addendum, 2026-12-13: WANLI stays out

The owner decided to keep WANLI, and Open-Jev's WANLI rows, out of all training data, both research and shipped. This replaces the earlier hold pending a reading of the terms. Arm G is final for B2: SNLI, MultiNLI, VitaminC, and Open-Jev without its WANLI and `customer-control` rows.

## Addendum, 2026-12-14: B4 trains the teacher first and checks it before distilling

Written before any B4 run. This tightens P-B4 and loosens nothing. #43's stage 8 variant B fine-tuned `nli-deberta-v3-small` and `-xsmall` on about 14K generated grounding items. Dev AUROC rose by only 0.001 and 0.008, and both models missed the human-label floor (92 of 100). Generated data alone therefore did not improve ranking at small sizes. That puts B4's assumption in doubt: that soft labels from a large teacher pass its ranking on to small students. B4 runs in this order:

1. Train the `deberta-v3-large` teacher alone.
2. Score it on dev-B, together with the human-label and swap floors.
3. Distil only if the teacher's dev-B AUROC is at least 0.812 (MiniCheck-RoBERTa-L's test AUROC; it scored 0.785 on dev in Lumen's harness), its average balanced accuracy is at least 74.0, and both floors hold.
4. Otherwise, use B3's one redesign or B4's one second data round, if not yet spent, and retrain the teacher once.
5. If the teacher still misses, stop and report to the owner before spending any GPU hours on students.

The 0.80 teacher AUROC in P-B4 is replaced by 0.812.

## Addendum, 2026-12-14: P-B13, answer repair

Written before any B13 run. Data: RAGTruth's train split only, for responses with annotated hallucination spans and for clean responses; its test split stays unread until B10. Splits are fixed by seed 13 into repair-dev-A (fitting) and repair-dev-B (measurement).

- **`drop` passes on repair-dev-B when:**
  - at least 80% of responses with an annotated hallucination have every hallucinated sentence removed;
  - at least 85% of sentences without an annotated hallucination are kept;
  - at least 95% of clean responses come back unchanged;
  - repair adds at most 10 ms p95 over plain verification on the same responses;
  - the swap and human-label floors hold.
- **`retrieve` ships only if** it beats `drop` on both of the first two figures, with a 95% bootstrap interval excluding zero, and adds at most 0.5 s p95.
- **`rewrite` ships only if,** on 200 repair-dev-B rewrites judged by the B11 judge, at least 90% are judged supported by the evidence and at least 95% introduce no new unsupported claim. Without B11 it ships switched off.
- **A mode that fails** ships switched off and is stated in the book. B13 does not block the release.

## Addendum, 2026-12-14: the supported cut and the floor data

Written before any retrained checkpoint was scored. This only tightens the floors.

- **Cut.** A checkpoint's floors are read at one supported cut: the threshold that maximises subset-weighted balanced accuracy on its dev-A scores (`fit_rule`, as in stages 5 and 6), written to its backend record before `benchmarks/train/btm/floors.py` runs. The partial cut is the lower of 0.2 and that value. The floor sets never choose a cut.
- **Counts already read.** `btm-g-base-s0` and `btm-g-small-s0` were first counted at a placeholder cut of 0.5 (human labels 93 and 93, swaps 101 and 102). They are re-counted at their dev-A cuts.
- **Floor data.** Before B3 items enter any training mix, every job group with an item that matches a floor item is dropped whole: the same normalised claim, a shared run of 8 words with a floor claim or premise, or claim word overlap of 0.8 or more. The drop count is recorded with the run.

## Addendum, 2026-12-14: the P-B3 redesign

The first check failed: 6 of 200 items were wrong (one-sided 95% upper bound 5.83%), with 3 in the scope family, above the limit of 2. All six were items meant to be unsupported that the owner read as supported.

The one redesign changes which generated items are used, with no new generation:

- an unsupported item is kept only if both judges give "supported" a probability below 0.05 (before: below 0.5);
- the scope family is dropped.

Both rules were chosen after seeing those six items, so only the fresh sample counts. It is 200 items at seed 3 from the kept set, without any item already labelled: 80 positives and 24 from each of the five remaining negative families. The pass rule is unchanged.

## Addendum, 2026-12-15: extra seeds for the noise tolerance

Written after B2's two-seed result and the P-B3 pass, and before any seed 2 or 3 run was pushed. P-B3 passed only at the 6% tolerance (4.52% is above 3% and above the 2% fallback), and two seeds per flip rate cannot resolve a 0.5-point loss.

- **Runs:** arm G at base size, seeds 2 and 3, with 0%, 3% and 6% of labels flipped, on the same data mix as seeds 0 and 1.
- **Reading:** P-B2's tolerance rule is applied to the mean dev-B score of all four seeds at each rate, with each run's supported cut fitted on dev-A as before.
- **The four-seed result binds, in one direction only.** The tolerance is the lower of the two-seed and the four-seed figure.
- **If that tolerance is below 4.52%, P-B3 fails.** Its one redesign is used, and no B4 student trained on B3 labels ships without those labels being redone and checked again.

## Note, 2026-12-20: the licence ADR's number

No rule changes. The text above calls the licence decision ADR 0022. On `main` that number belongs to the adapter rehearsal pack, so the tiered-verifier ADR is filed as [ADR 0026](../adr/0026-tiered-verifier.md). Every "ADR 0022" above means that file.
