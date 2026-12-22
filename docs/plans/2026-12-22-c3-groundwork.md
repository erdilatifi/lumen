# C3 groundwork: students, cascade, combiner

Groundwork for C3 of the checker track ([targets](2026-12-20-next-level-targets.md), rule P-B4 in [`docs/prereg/2026-12-13-beat-the-market.md`](../prereg/2026-12-13-beat-the-market.md)). It covers what can be settled before the C2b pilot reports. It is not a preregistration, starts no run and changes no rule.

**Status words.** *Measured*: from a committed result or recomputed here from the per-claim records of a named run. *Computed*: from a formula or simulation. *Estimate*: neither.

## 1. What this found

1. **The accurate student is a long shot under today's bar.** Base-size students trained on gold labels average 68.38 on dev-B (four seeds, measured). P-B4 asks 73.0, so distillation must add 4.62 points. The only earlier teacher-label test at this size added 0.67 (interval -0.86 to +2.17, `btm-b2-runs.md`), from a teacher that scored 80.5 on 300 claims. That test used other data, so it is evidence, not proof. P-B4 also asks for an AUROC of at least 0.79, and that gap is as serious: the same four students average 0.734, the C2 teacher has 0.738, and even the ensemble of item 4 has only 0.758 (measured).
2. **P-B8's 40% escalation and its 0.20 s p50 do not fit together.** The plan says that p50 stays the fast tier's when fewer than half the claims escalate. That is wrong: the slower claims move the median. At 40% the replayed p50 is 0.33 s.
3. **Real scores are kinder to a cascade than the outside model.** Small to the C2 teacher keeps 93 to 98% of the gain at 40% escalation on dev-A, depending on how the band is fitted; the outside model predicts about 70%. The interval is wide (section 4).
4. **Averaging our own checkpoints ranks claims better than the teacher alone**: AUROC +0.011 on dev-A and +0.020 on dev-B, both intervals above zero. Balanced accuracy on dev-B does not improve (-0.43, interval -1.48 to +0.72). It earns a test as a label source, not adoption.
5. **A fallback for the accurate tier exists.** A cascade from small to large replays at p50 0.40 s and p95 4.96 s, inside the accurate bounds, although large alone is outside them. It does not meet P-B4 as written, because P-B4 asks for a student, and it needs more RAM than P-B8 and P-B10 allow. Using it would change those rules (section 7, decision 2).

## 2. Data used

- **Dev-A of seven subsets**, 4,200 claims: ExpertQA, FactCheck-GPT, LFQA, RAGTruth, Reveal, MediaS, MeetB. These are in C2b's fit set. The dev-A claims of CNN, XSum, WiCE and ClaimVerify belong to C2b's measure set and were not used for any score here.
- **Dev-B, once**, 3,835 claims, also in C2b's fit set: only the ensemble check in section 1, item 4. The recipe was fixed on dev-A first. The scores had already been read. This reuse is logged in `benchmarks/aggrefact/reads.jsonl`, in the entry of 2026-12-22 for `btm-C3`.
- **Latency**: the B1 records of run 49134558319, 1,100 dev claims, two threads, no labels used. They come from random heads and replayed scores.
- The teacher-label gain in section 1, item 1 is quoted from `btm-b2-runs.md` (its arm T is run 49386897666), not recomputed from per-claim records.
- Scores: runs 47918351704, 49271871658, 49417914727 and 50700329918; probe signals from `aggrefact-2026-12-08-stage5-shards`. No model was run. No test or lock split was read.

Dev-A numbers are higher than dev-B numbers for the same model, probably because four subsets are left out. Compare them only with each other. Cuts are fitted on one half and scored on the other, over repeated splits, unless a line says otherwise.

## 3. Where the outside solutions fit

The outside notebook is unverified input. Its labels do not match the stages one to one:

| Notebook | Topic | Stage and rule |
| --- | --- | --- |
| Problem 2 | cascade | C5, P-B8 |
| Problem 4 | combiner | C5, P-B7 |
| Problem 5, first half | aggregation over windows | C5, P-B5 and P-B6 |
| Problem 5, second half | latency by model shape | already settled by B1 |

Problem 5 also asked which distillation objective to use and how much synthetic data helps. The notebook has no calculation for either, so section 5 rests on this project's own evidence.

## 4. Ideas

| Idea | Decision | Reason |
| --- | --- | --- |
| P2: predict the cascade from two normal score distributions and an error correlation | reject as a forecast | Recomputed: at correlation 0.6 it keeps 70% of the gain at 40% escalation, at 0.8 it keeps 73%. Real small to teacher (correlation 0.69) keeps 98%, small to MiniCheck (0.61) keeps more than all of it. Use real scores. |
| P2: escalate the claims nearest the cut | adopt | On dev-A, small 71.73 and teacher 74.19: the cascade gives 73.62, 74.03, 74.15 and 74.26 at 20, 30, 40 and 50% escalation. |
| P2: fit one band width around the cut, not two free ends | adopt for C5 | Held-out half: 74.00 with one width against 73.55 with two ends, at up to 40% escalation. The two-ended fit looked better on its own half (75.11 against 74.70), so it overfits. The spread between splits is 0.64, so this is a lean, not proof. `cascade_band.py` fits two ends today. |
| P2: use both scores on escalated claims | reject for now | Small to teacher at 40%: 74.10 with both, 74.15 with the teacher's score alone. It helps only with a more different second model (MiniCheck at 40%: 74.39 against 74.15). Running both models on every claim, the notebook's strongest variant, breaks P-B8's 40% cap. |
| P2: choose the escalated share from a budget on mean latency | reject | The bars are on p50 and p95, not the mean, so a mean budget would not show whether a bar is met. |
| P2: expect a wide interval on the cascade's accuracy (half-width 1.6 points at n=3,000) | adopt | Dev-B agrees: a standard error of 1.02 points (section 5). Report the interval beside every cascade figure. |
| P2: a cascade can beat its slow model | adapt | Seen on dev-A for small to base (72.67 at 20% against 71.99), but the base gain over small there is only 0.26 points, so a "share of gain kept" means nothing for that pair. |
| P4: monotone logistic combiner over the score and the exact signals | adopt as the C5 candidate | Leave-one-subset-out on dev-A: g-small +1.16 points (worst subset -1.84), g-base +1.06 (worst -0.67), C2 teacher +0.33 (worst -0.92). AUROC +0.016 to +0.020. The shipped model's refit gained only 0.22 (`btm-b3-combiner-refit.md`), so the gain depends on the model and must be measured again on the final students. |
| P4: monotone boosted trees | reject | In the notebook's own simulation trees trail logistic at every size: 71.85 against 73.73 at n=300, 73.98 against 74.28 at n=3,000. |
| P4: hard veto on a mismatch | reject as an addition | The notebook's veto adds 0.03 at n=300 and costs 0.06 and 0.08 at n=1,000 and 3,000. The engine already has its number and unit guards. |
| P4: hand-written rule instead of a fitted combiner | reject | In the notebook it scores 69.52, below the single score's best cut (72.44) and logistic (73.73 at n=300). |
| P4: accept the combiner only if the lower bound of its cross-validated gain is above zero | adapt | In the notebook this finds a true gain of 1.9 points 65% of the time at n=1,000 and 97% at n=3,000. Report the bound beside P-B7's own rule, which stays as it is. |
| P4: bound the gain in advance by formula | reject | The formula is only valid when the correlation is below the ratio of the two models' strengths. The notebook prints values outside that range without a clamp. Use the leave-one-subset-out gain. |
| P5: replace max over windows by log-mean-exp or softmax-weighted mean | adapt: test at C5 | Recomputed simulation: with a cut per document length the choice does not matter (16 windows: 0.627 max, 0.629 log-mean-exp, 0.628 softmax). With one cut for all lengths, max falls to 0.568 while log-mean-exp holds 0.629 and softmax 0.612. The product uses one cut, so this could be a real edge. It cannot be tested from committed records: they leave out low window scores. |
| P5: mean over windows | reject | Same simulation, 16 windows: 0.561 with its own cut, 0.500 with one cut. |
| P5: mean of the top three windows | reject | In the notebook, 16 windows: 0.623 with a cut per length, no better than max (0.630), and 0.601 with one cut, below log-mean-exp above. |
| P5: shortlist about two or three windows | keep as is | The product already reads the closest three. The notebook's best values are at two and three (0.678 each). |
| P5: latency by model shape | reject as evidence | Measured on random graphs on another machine. B1 measured the real engine. |
| New: average several of our own checkpoints as the label source | adapt: one arm in C3 | Section 1, item 4. Equal weights on standardised log-odds: C2 teacher, mean of four g-base seeds, mean of two g-modernbert seeds. |
| New: temperature on soft labels | fallback only | 58% of the C2 teacher's dev-A scores are below 0.01 or above 0.99, so its soft labels are close to hard ones. The softening that suits AggreFact (about 4.4 on dev-A) must not be used, because no AggreFact data may shape a shipped model. If needed, fit it on held-out training pairs. |
| Ranking loss, or matching hidden layers | reject for C3 | No evidence at this size in the notebook or the project, and each adds a setting to tune. |

FactCG was left out of the cascade tests: its export scores at chance here (AUROC 0.48), as already recorded in `aggrefact-2026-12-08-checkers-dev.md`.

### Cascade latency

Replay of B1's per-claim times, all 1,100 claims, escalating at random:

| Escalated | small to base, p50 / p95 s | small to large, p50 / p95 s |
| ---: | ---: | ---: |
| 0% | 0.187 / 1.20 | 0.187 / 1.20 |
| 5% | 0.201 / 1.28 | 0.205 / 1.33 |
| 20% | 0.256 / 1.82 | 0.280 / 3.67 |
| 40% | 0.328 / 3.01 | 0.399 / 4.96 |
| 60% | 0.422 / 3.58 | 0.600 / 6.44 |

With the real small-model band, on the 442 claims that have both a score and a time, small to base has a p50 of 0.200 s at 20% and 0.279 s at 40%. Those claims are quicker than the full set (small alone 0.172 s), so this is the kinder reading. So a p50 of 0.20 s allows just under 5% escalation in the full replay and about 20% in the kinder reading. Small to teacher keeps only 37% of the gain at 10% and 77% at 20%.

The 98% check is also hard to resolve. With a cut and band fixed on all of dev-A, small to teacher at 40% keeps 93%, 95% bootstrap interval 59 to 127%, and only 32% of resamples reach 98%.

## 5. C3 design

### Fixed now, whatever the pilot says

- **Sizes.** Fast: `deberta-v3-small`. Accurate: `deberta-v3-base`. Both at two ONNX threads. At one thread small misses the fast p50 bound (0.299 s) and base misses the accurate one by 8 ms.
- **Gold data.** Arm G plus the full B3 items, hard labels. Teacher scores are not used on these pairs: the teacher trained on them, so its scores there mostly repeat the labels.
- **Unlabelled data.** The pairs built by `benchmarks/train/btm/pairs.py`, capped at 220,000, after its eight-word overlap filter against the evaluation documents. The teacher's score is the target.
- **Loss.** Cross-entropy against the soft target, one pass over the data, as `student.py` does now.
- **Never used.** Decido-1 labels, ANLI, WANLI, any AggreFact text or label. Weights stay private.

### Arms

| Arm | Data | Purpose |
| --- | --- | --- |
| D0 | gold only | Control. Without it, extra B3 data and distillation cannot be told apart. |
| D1 | gold + unlabelled pairs, teacher's soft labels | The planned recipe. |
| D2 | as D1, labels from the average of section 4 | Tests the ensemble edge. |

Run order: base size first, two seeds per arm, because the accurate bar carries the risk. Then train the fast size, two seeds, with the better of D1 and D2.

**Proposed early stop, to be fixed in the preregistration:** compare macro AUROC on old dev-B. Continue only if the better of D1 and D2 beats D0 by at least 0.010, the margin C2b's pilot uses. The four g-base seeds have a standard deviation of 0.004 on dev-A, so a two-seed difference has a standard error of about 0.004 (estimate). Picking the better of two arms adds some luck; the preregistration must allow for it. This stop is an extra gate on GPU time. It does not replace any P-B4 clause.

The stop ends work on the accurate size only. The fast size has its own bar and is the likelier pass, and the targets say to ship the size that passes, so it is still trained: with the better of D1 and D2 if the stop is passed, otherwise with whichever of the three arms has the highest base-size AUROC.

### Code changes for the build

1. `distil.py` has the teacher's name fixed as `btm-b4-teacher-s0`. Make it a job setting and refuse to run if the named teacher has no passing result.
2. Add arms D0 and D2 to `train_b2.py`. D2 needs several checkpoints scored one after another, and each one's log-odds standardised on the unlabelled pairs.
3. Store soft labels at full precision. Four digits turn 3.5% of the C2 teacher's dev-A scores into exact 0 or 1.
4. Upload the soft labels with the pair file's hash, so that students and seeds share one file.
5. Log every window score, including low ones, in the next scored run, so that C5 can test the window aggregation.

Check before the build: that the pair file has been generated, and that all seven D2 checkpoints are still in the private store. Neither was checked here.

### Chance of passing

The bootstrap standard error of balanced accuracy on dev-B is 1.02 points (C2 teacher, computed). A student whose true score sits exactly on a bar passes that clause half the time. For an 80% chance it needs about 0.86 more: **73.9 for accurate, 70.4 for fast**. Gold-only starting points are 68.38 and 68.14, so the gaps are about 5.5 and 2.2 points. The fast bar is plausible; the accurate bar needs distillation to do much more than any run here has shown.

These figures cover the balanced-accuracy clause alone, so the chance of passing P-B4 as a whole is lower. The accurate student must also reach an AUROC of 0.79 (gold-only 0.734, a gap of 0.056). Both sizes must also meet the latency bounds and the common floors, and P-B4's other clauses apply unchanged.

INT8 is a second risk. Every B2 student missed the 0.03 limit on the largest score gap (0.051 to 0.412). C4 owns that, but C3 students should be scored as INT8 files, as before, so no accuracy is lost later unseen.

## 6. What depends on the C2b gate

| Outcome | What it means for C3 |
| --- | --- |
| **Pilot stops** (two-seed mean AUROC below 0.7441) | C2b ends, the track goes back to the owner, and C3 does not start. Sections 4 and 5 stay on file. The combiner and window tests do not need a teacher and could still run on the shipped model or a gold-only student, if the owner wants them. |
| **Pilot passes, teacher misses** (balanced accuracy below 74.0, AUROC below the bar, or a floor) | Same: no GPU time on students. The small-to-teacher cascade is not available either, since the teacher itself does not ship. |
| **Teacher passes** | Preregister C3 with the open values below, then build. |

Open until the teacher passes:

- **Two-way or three-way head.** If the pilot passes, students take the three-way head for gold pairs. Soft pairs then set only the "supported" share, as the C2b loss already allows.
- **D2's members.** Replace the C2 teacher with the C2b teacher, and add the two C2b base seeds. The gain must be measured again on the fit set: a stronger teacher may leave less to add.
- **D0 at base size.** Rerun it with the C2b head; the C2b pilot seeds use arm G data without the full B3 items, so they are not this control.
- **All cascade figures.** They used the C2 teacher as the slow model.

## 7. Decisions for the owner

None blocks the pilot. **Each recommendation below would change a preregistered rule; none is in force.** Decisions 1 and 2 loosen one. The preregistration allows that only with the owner's written decision and a fresh sample or split, and dev-B is neither. Until then the original bars stand. If a change is accepted, the result against the original bar is still reported beside the new one, as a miss where it is a miss.

1. **P-B8 cannot be met as written on this evidence.** Its p50 of 0.20 s and its 98% share of the gain pull against each other. Options: judge the cascade by the accurate tier's bounds (p50 0.73 s), keep 0.20 s and accept a smaller share, or drop the cascade. *Recommended: the accurate tier's bounds, decided before any cascade is scored on dev-B.* This raises the p50 limit from 0.20 s to 0.73 s in P-B8, in P-B10's cascade row and in the plan's Targets table. P-B11 has its own 0.20 s limit on local p50, which this does not change. Keeping 0.20 s with a smaller share would loosen the 98% clause instead.
2. **May the accurate tier be a cascade ending in the large teacher, if no base student reaches 73.0?** It would keep most of the teacher's accuracy inside the accurate latency bounds. The cost is memory: 487 + 1,819 = about 2.3 GB for both models (estimate, sum of B1 peaks), above P-B8's 2.0 GB. *Recommended: allow it as a named fallback in the C3 preregistration.* This changes P-B4 (a cascade in place of a student) and raises the 2.0 GB limit in P-B8 and P-B10. The base student's own P-B4 result is still reported as a miss.
3. **Which claims judge the students?** P-B4 says dev-B, but C2b uses dev-B for its pilot gate and for fitting the teacher's cut, and C3's early stop would use it too. The C2b measure set is fresher, but the teacher will have been read on it. *Recommended: dev-B for the early stop, one read of the measure set for the final students, stated as its second use.* This changes P-B4's measuring set, so the students' dev-B result against P-B4 is reported beside it. The measure set is not fully fresh either: C2b's preregistration says its CNN, XSum, WiCE and ClaimVerify claims were used before to fit cuts.

### Choices recorded on 2026-12-22

Status: chosen by the orchestrator under the owner's delegation of 2026-12-22, owner confirmation pending. They change P-B8, P-B4 and P-B10. The preregistration asks for the owner's written decision and a fresh sample or split; dev-B is neither. No changed bar is in force until the owner has confirmed it and a fresh sample or split is named. The original bars are the ones that count.

1. **Cascade (P-B8).** Judge it by the accurate tier's latency bounds, in a dated addendum before any run, because the original bounds conflict at 40% escalation. Also report it against the original P-B8 bounds; a miss there is a miss.
2. **Accurate tier.** A small-to-large cascade is a named fallback with its own row if no base student reaches 73.0. It does not meet P-B8's 2.0 GB; about 2.3 GB (estimate) is reported as a miss.
3. **Students.** Dev-B for the early stop, then one read of the C2b measure set, declared in the preregistration as its second use.

The C2b pilot missed its gate on the same day ([result](../../benchmarks/results/btm-b2-runs.md#c2b-the-pilot-gate-2026-12-22)), so C3 does not start and none of the three is used now. If the owner reopens C3, check first that the unlabelled pair file exists and that all seven checkpoints are still stored.

## 8. Who owns the rest

| Item | Stage |
| --- | --- |
| Early stop, arms, read set, fallback | C3 preregistration |
| Log line in `reads.jsonl` for the reuse of dev-A and dev-B scores here (run 50700329918, no new scoring) | Done with the C2b pilot result |
| INT8 gap | C4 |
| One-width band, combiner on the final students, window aggregation | C5 |
| Correcting the p50 sentence in `2026-12-beat-the-market.md`, B8 | C5 preregistration, with decision 1 |
