# Stage 5 design: a calibrated probability next to a claim

Written on 2026-12-22. Docs only: nothing here is built. The scored test is fixed in `docs/prereg/2026-12-22-display-probability.md`.

Every number marked **(estimate)** comes from an uncommitted script run on the 9,585 dev claims (11 subsets) in `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards`. Labels were drawn at random within a subset. Brier and calibration error were measured on the subset's other claims, 20 draws per subset unless stated, and averaged over subsets. These claims have been studied before, so the numbers choose the design. They are not results.

## What is wrong today

| Problem | Where |
| --- | --- |
| The trace drawer shows the raw checker score, which is not a probability: Brier 0.270, calibration error 0.261 (estimate) | `web/src/components/trace-drawer.tsx:52` |
| The learner stores a calibration for display, but nothing reads it | `display_alpha`, `display_beta` in `crates/lumen-store/src/artefacts.rs` |
| That stored calibration is shifted by an estimate of the base rate made from unlabelled scores, and the estimate is often badly wrong | `em_prevalence` and `label_shift`, called in `recipe.rs` |
| Labels from different checkers are fitted together | `audit_labels_with` has no filter on `backend` |

The third row matters most. With 100 labels, the true supported share of AggreFact-CNN is 0.87 and the estimate says 0.04. For RAGTruth it is 0.91 against 0.11 (estimate, mean of 10 draws). Showing the stored calibration would give a Brier score of 0.339 at 100 labels, worse than the raw score (estimate).

## Chosen design

1. **Method.** Platt scaling per collection, fitted on that collection's own trusted audit labels, with the existing default prior: slope 1, intercept 0, both with standard deviation 1. It is already in `fit_platt`. No shift by an estimated base rate.
2. **No global prior.** See "Departures from the plan".
3. **Which labels.** Trusted, audit-drawn labels from the same collection, the same checker backend and the same verifier artefact as the claim being shown. The newest 1,000 at most.
4. **Guarded claims are left out.** When a rule overrules the score, so that the verdict and the side of the cut disagree, the claim is neither used in the fit nor given a probability. A high number beside "not supported" would mislead. On dev this is 1% to 13% of claims, by subset (estimate).
5. **When it is fitted.** At 50, 100, 200 and 400 labels, then at each doubling. Not at every new label: each extra look is another chance to pass by luck.
6. **When it is shown.** Only if it passes the plan's promotion rule at the latest look: five-fold cross-validation, Brier gain over the raw score with a lower 95% bound (mean minus 1.96 standard errors) above 0. Folds and standard errors go by answer (`trace_id`), because claims of one answer are related.
7. **When it is withdrawn.** When the backend or verifier artefact changes, when the collection's drift alarm rolls back, or when a later look fails.
8. **What the user sees.** The verdict always. Beside it a whole percentage, or "not enough labels yet" below 50 labels, or nothing when the rule did not pass. Percentages are capped to 1-99. The learning panel shows the number of labels, the date of the fit and the reliability table.
9. **It decides nothing.** The value is added after the release decision, as a new optional field `calibrated` on the claim. The stored `probability` field already exists and drives label sampling, so it is not reused. A test runs the same answers with the field absent, correct and random, and requires identical verdicts, cuts, withheld sentences and sampling.
10. **Off by default** until the preregistered test passes.

The raw `score` stays in the API. `gate_calibration`, G1 to G6, cuts and the certified cut are not touched.

## Why Platt with the default prior

Brier score, lower is better (estimate):

| Method | 20 labels | 50 | 100 | 200 | Calibration error at 50 |
| --- | --- | --- | --- | --- | --- |
| Raw score | 0.270 | 0.270 | 0.270 | 0.271 | 0.261 |
| Constant base rate | 0.178 | 0.174 | 0.173 | 0.172 | 0.070 |
| **Platt, default prior** | 0.157 | 0.146 | 0.143 | 0.141 | 0.080 |
| Platt, prior deviation 0.5 | 0.168 | 0.149 | 0.144 | 0.142 | 0.094 |
| Platt, no prior | 0.160 | 0.146 | 0.143 | 0.142 | 0.082 |
| Platt, prior from the other subsets | 0.155 | 0.146 | 0.143 | 0.142 | 0.080 |
| Platt, default prior, shifted base rate | 0.459 | 0.417 | 0.339 | 0.267 | 0.403 |
| Beta calibration, same kind of prior | 0.156 | 0.145 | 0.142 | 0.140 | 0.078 |
| Isotonic | 0.169 | 0.152 | 0.146 | 0.142 | 0.092 |
| Venn-Abers, midpoint form | 0.157 | 0.147 | 0.144 | 0.141 | 0.087 |

Against Platt at 50 labels, paired over the 11 subsets with 60 draws each (15 for Venn-Abers), Student t interval (estimate):

| Rival minus Platt | Difference | 95% interval |
| --- | --- | --- |
| Beta | -0.0008 | -0.0027 to +0.0010 |
| Venn-Abers | +0.0013 | -0.0007 to +0.0034 |
| Isotonic | +0.0063 | +0.0040 to +0.0085 |

Beta and Venn-Abers tie with Platt. Platt is chosen because it exists, has two parameters and is explained in the book. The expected result of the scored test is "much better than the raw score, equal to standard methods". That is not a win over rivals.

A dry run of the preregistered procedure (labels drawn by document, guarded claims removed, 50 labels, 40 draws) gives raw 0.273 and Platt 0.145: gain 0.128 (0.059 to 0.202 over subsets), and the smallest gain of any subset is 0.011 (estimate).

The promotion rule (estimate):

| Labels | Shown | Shown although the raw score is right |
| --- | --- | --- |
| 50 | 47% of draws | 3.8% |
| 100 | 68% | 0.7% |
| 200 | 93% | 0.2% |
| 400 | 100% | 0.1% |

Over the four looks together, a probability is shown at least once in 4.4% of 2,000 simulated collections whose raw score is already right. So half of the collections will still show no number at 50 labels, and that is intended. In 40 draws per subset, one shown fit at 50 labels was worse than the raw score by 0.025.

Wrong labels cost little: with 5.5% of labels flipped at random, Brier rises by 0.003 (estimate).

## The owner's solutions, idea by idea

The notebook was read as data. Its simulations are synthetic. The exact binomial numbers used here were recomputed and match.

### Problem 3: calibration from few labels

| Idea | Decision | Reason |
| --- | --- | --- |
| Temperature scaling | Reject | One parameter, no intercept. The measured intercept across datasets is far from 0 (0.82 in the 2026-12-20 audit), and temperature scaling cannot correct that |
| Platt scaling | Adopt | Best at 100 labels in the notebook, tied for best on dev data |
| Beta calibration | Rival only | Best in the notebook from about 1,000 labels. A tie here up to 200. Reconsider if collections reach 1,000 labels |
| Isotonic regression | Rival only | Worst at small samples in the notebook. Worse than Platt at 50 labels here, whole interval |
| Venn-Abers point value | Rival only | A tie |
| Venn-Abers interval shown to users | Reject | It covers a pair of predictions, not the chance for this claim, and non-experts would read it as that. It stays in the learning panel at the cut, where it is today |
| Base rate from unlabelled scores (EM) | Reject | The notebook finds it works only when the score distributions do not move. Here they do, and it is worse than the raw score at 50 and 100 labels |
| Correct only the intercept with about 100 labels | Reject for now | Full Platt on the same labels already beats the raw score. It would need a global slope, which the design does not have |
| Binned calibration error is too high at small samples | Adopt | Brier is the primary measure. Calibration error is secondary |
| Debiased calibration error with an interval | Adopt | Reported beside the binned one. The notebook's intervals cover too rarely at 200 items (0.66 to 0.92), so no interval is given below 500 |
| Minimum labels per domain | Adapt | 50 to be considered, and the promotion rule decides. Not a fixed number that promises quality |

### Problem 1: guarantees on the error rate

These ideas are about the certified cut, not the displayed probability. The plan forbids changing gates here, so none changes code.

| Idea | Decision | Reason |
| --- | --- | --- |
| Exact Clopper-Pearson bounds | Already in place | 63 of 1,280 gives 0.0380 to 0.0625 two-sided and 0.0604 one-sided, so 5% is not shown. At most 50 errors would show it. The brief's 0.0352 to 0.0643 is not the exact interval |
| Sample sizes for 80% power | Adopt in the book | At a 5% cap the first size that reaches 80% is 601 answers for a true rate of 3%, 1,148 for 3.5% and 2,698 for 4% |
| Learn-then-Test, fixed sequence | Already in place | `fixed_sequence` in `certified_cut`. The notebook finds it valid with the best coverage of the valid methods |
| Bonferroni over thresholds | Reject | Valid, lower coverage |
| Split the data for choosing and testing | Reject | Valid, lower coverage, and labels are few |
| Conformal risk control | Reject | It controls the average risk. In the notebook 40-50% of single runs exceed the cap, so it does not support "at most 5% with 95% confidence" |
| Divide the confidence over three gates | Not in this stage | It applies only when three claims are certified at once. It would raise the sizes to 873, 1,634 and 3,856. It belongs to whoever certifies them together |

## What the book must say

- The certified cut can only tighten. The gate adds a noise charge of 0.055, which is above the 0.05 cap, so no number of labels can certify a looser cut (finding B11). With no charge 59 error-free labels would do, with 0.02 it is 99 and with 0.04 it is 299.
- The shown percentage is about claims like this one in this collection. It is not a guarantee for one claim.
- Changing the noise charge is a safety decision for the owner and is not part of this stage.

## Departures from the plan

1. **The global prior is skipped although usable data may exist.** The plan skips it only when no permissively licensed human-labelled set of 500 claims exists. Two reasons. A prior fitted on the other subsets, which is the best case, changes Brier at 50 labels by 0.0000 (-0.0005 to +0.0005, estimate). And the sets that qualify are worth more as unseen test data.
2. **Fixed looks, folds by answer, the backend filter and the guarded-claim rule** are additions. The plan's promotion rule itself is unchanged.
3. **Unseen data is added to the test.** The plan names no data. The 11 subsets were used to choose this design, so they cannot confirm it alone.

## Known limits

- Labels are only as good as the reviewers.
- A collection that changes slowly keeps its old probability until the next look or an alarm.
- Few collections will reach 50 audit labels quickly. Most users will see "not enough labels yet" at first.
- English only in the test.
- The stored `display_alpha`, `display_beta` and `prevalence` stay in old and new calibration records, because the learning evaluation is tied to that recipe. The book says they are not shown.

## Owner decisions

1. Whether the display is on by default after the test passes. Recommendation: yes, because it changes no decision.
2. The noise charge of 0.055. No recommendation here.
