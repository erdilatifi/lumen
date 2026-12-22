# Displayed probability (Stage 5)

Fixed on 2026-12-22, before the feature exists and before any unseen set below was downloaded or scored. Design: `docs/plans/2026-12-22-stage-5-design.md`. Later changes are dated addenda in separate files. There is one scored read of the unseen sets.

## Question

After a collection has 50 trusted labels, is the displayed probability closer to the truth than the raw score, without harming any single dataset?

## Data

**Set A, already seen.** The 9,585 dev claims of 11 subsets in `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards`, first system in each shard. The design was chosen on them, and a dry run of the procedure below at 50 labels with 40 draws was already made on them (gain 0.128). A1 and A2 therefore check the build, not the idea. No new model run.

**Set B, unseen.** Public data, licences as stated on the dataset cards. Nothing in the repository on `main` refers to HAGRID or FaithDial.

| Set | Source and revision | Files | Claim | Evidence | Supported | Not supported | Group |
| --- | --- | --- | --- | --- | --- | --- | --- |
| HAGRID | `miracl/hagrid` at `b2a085913606be3c4f2f1a8bff1810e38bade8fa`, Apache-2.0 | `hagrid-v1.0-en/train.jsonl` and `hagrid-v1.0-en/dev.jsonl` | an answer sentence, citation marks removed | the quotes it cites, or all quotes of the question if it cites none | `attributable` is 1 | it is 0 | question |
| FaithDial | `McGill-NLP/FaithDial` at `7a414e80725eac766f2602676dc8b39f80b061e4`, MIT | `data/valid.json` | `original_response`, or `response` when that is empty | `knowledge` | `BEGIN` is exactly `Entailment` | `BEGIN` contains `Hallucination` | dialogue |
| VitaminC | `tals/vitaminc` at `be6febb761b0b2807687e61e0b5282e459df2fa0`, CC BY-SA 3.0 | `dev.jsonl` | `claim` | `evidence` | `SUPPORTS` | any other label | page |

Claims with no label, another label, or empty text are dropped. Files named `test` are never opened. Each set is cut to 3,000 claims by adding whole groups in the order of `random.Random(20261222).shuffle` over the sorted group names, until the next group would pass 3,000. A set counts only if it then has at least 400 claims, 50 of each class and 50 groups. If fewer than two sets count, the unseen part is not judged and the feature stays off.

VitaminC's train split was training data for candidate checkers of this project. The split used here was not. The checker scored is the default one, `nli-deberta-v3-xsmall`, whose card names SNLI and MultiNLI.

Only scores, labels, group hashes and claim hashes are committed. No dataset text.

## Scoring

The default checker at the frozen commit scores each claim of set B once, on a free GitHub runner, through the same path as `lumen@<ref>` in `aggrefact.yml`. The frozen commit is the merge commit of the build PR. A claim that fails to score is retried once and then dropped and counted. If more than 2% are dropped in a set, that set does not count.

## Methods

Raw score; Platt with prior mean (1, 0) and deviation (1, 1), which is the feature; beta calibration on `ln s`, `-ln(1-s)` and 1 with prior mean (1, 1, 0) and deviation 1; isotonic regression by pool-adjacent-violators, linear between points; Venn-Abers with the value p1 / (1 - p0 + p1); the constant (supported + 1) / (n + 2). Scores are clipped to 1e-6 from 0 and 1 before a logarithm. Every method gets the same labels.

## Procedure

For each set or subset, and for n of 20, 50, 100 and 200 labels, 200 draws with a new `numpy.random.default_rng(20261222)`. A draw shuffles the groups and takes whole groups until n claims are reached, cutting the last group to fit. Set A groups claims by document, using the length key of the learning simulation. The other groups are the evaluation claims. Claims left over from the cut group are not used. A draw with fewer than 20 evaluation claims is dropped, and a set with fewer than 100 draws left at some n is not reported at that n. If that happens at n = 50 for a subset of A, A1 fails. If it happens at n = 50 for a set of B, that set does not count.

Rule-overruled claims, where the verdict and the side of the cut disagree, are removed before drawing, as in the product. On set A the cut is 0.55, where the shard run (48291373993) switches from not supported to supported. On set B it is the supported cut of the frozen commit. The number removed is reported.

**Primary measure.** Brier score on the evaluation claims, averaged over the draws. Gain is the raw score's Brier minus the method's.

## Pass

All four at **n = 50**, for Platt:

| | Bar |
| --- | --- |
| A1 | Mean gain over the 11 subsets, each counted once: lower end of the 95% interval above 0, from 10,000 bootstrap resamples of the subsets |
| A2 | No subset of A is worse than raw by more than 0.02 |
| B1 | Mean gain over the sets of B that count, each counted once: lower end of the 95% interval above 0 |
| B2 | No set of B is worse than raw by more than 0.02 |

B has too few sets to resample sets. The interval of B1 comes from 2,000 resamples of the groups inside each set, with 20 draws for each resample, so B1 speaks about these sets and not about all possible collections. A group drawn twice stays on one side of the split.

Also required, from the build's own tests: verdicts, cuts, withheld sentences and label sampling are identical with the field absent, correct and random.

## What each outcome means

- All pass: the feature may be turned on by default. The documentation may state the measured Brier scores.
- A1 or A2 fails: the implementation differs from the design's script. The cause is found and written down before anything else, and B is not scored.
- B1 or B2 fails: the feature stays off, and the documentation says on which data it failed.
- No bar is changed, no prior is refitted and no set is dropped after B has been read.

A is therefore computed first, and B is scored only after A1 and A2 pass.

## Rivals

Platt against beta, isotonic and Venn-Abers at n = 50, on A and B separately: paired difference in mean Brier with the intervals above at 1 - 0.05/3. "Better than" a rival needs the whole interval on Platt's side in both A and B. Otherwise the result says "no difference shown", or that the rival is better. A better rival is reported and changes nothing in this stage. The constant base rate is reported for scale.

## Also reported, not judged

- All methods at 20, 100 and 200 labels.
- Log loss, with probabilities clipped to 0.001 and 0.999; calibration error with 15 equal-mass bins; the debiased root-mean-square calibration error with ten equal-mass bins and the within-bin variance, with an interval from 2,000 bootstrap resamples of the groups where at least 500 evaluation claims exist; calibration slope and intercept; the reliability table; the risk-coverage curve. Platt with a positive slope keeps the order of the scores within one collection, so its risk-coverage curve there equals that of the raw score.
- The promotion rule: how often the probability would be shown at each n, the gain in the draws where it is shown, the largest loss, and how often it is shown at least once over 50, 100, 200 and 400 labels in 2,000 simulated collections whose raw score is right by construction, with 1, 3 and 5 claims per answer. Folds and standard errors go by group, as in the product. The review's script gave 4.8%, 5.6% and 6.6%.

## Not covered

Other languages, label errors, slow drift, and checkers other than the default. If a new checker ships, the fit is measured again under an addendum.
