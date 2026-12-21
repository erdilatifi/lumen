# Capability evaluation, addendum 6: H-E selection without report data

Dated 2026-12-21. Fixed before any code for it exists and before the run it describes. It covers H-E (verdict memory against GPTCache) and one scored run of H-E alone. The [preregistration](2026-12-16-capability-eval.md) and addenda 1 to 5 stay in force wherever this file does not say otherwise.

## What was already seen

This is written after run 50780878105 (commit `a93a9c0`) was read. That run reported H-E as `not run (not measured)`. `benchmarks/results/capeval/memory.json` holds these H-E numbers, all from the report slice:

| Number | Seen value |
| --- | --- |
| Lumen, error rate on repeats with a trusted label | 0.2942 |
| Lumen, stale-serve rate | 0 |
| GPTCache stale-serve rate: `exact_claim`, `exact_claim_evidence`, `similar_0.8`, `similar_0.9` | 0.0893, 0, 0.1113, 0.0948 |
| Repeats, edited repeats | 28,754 and 5,452 |

No GPTCache error rate, selection score, difference, bootstrap draw or interval was written, because the selection side had no trusted label. No H-E outcome was therefore seen.

The stale-serve rates do say something about the choice below. An exact cache keyed by claim and evidence cannot hit an edited repeat, so `exact_claim_evidence` is likely to be the only arm that passes the safety bar on the selection slice too. That follows from the key and was predictable before the run.

One count was made for this design, on the sim-holdout slices only, with no error rate computed (see "Sample size").

## The fault

H-E simulated each collection's sim-holdout slice alone. A reviewer earns trust after 20 answered controls (`MIN_CONTROLS_ANSWERED`), one slice is too short for that, and so no label was trusted.

A first repair (PR #98) replayed the report slice before the selection slice. Rival caches and the label model's trust then held report labels when the variant was chosen, which breaks "Selection and report on different data". It is not used.

A second path existed in the code from the start: the best rival was chosen among the arms whose stale-serve rate passed on the **report** slice. That also lets report labels change the choice.

## Hypothesis

Unchanged. Lumen `l0` has a lower error rate than the best GPTCache variant on repeats that had a trusted label when they arrived. The test is two-sided, so Lumen can trail.

## Arms

Unchanged: Lumen `l0` at its shipped defaults, and GPTCache `exact_claim`, `exact_claim_evidence`, `similar_0.8` and `similar_0.9`.

## Slices

| Side | Data | Simulation |
| --- | --- | --- |
| Selection | the sim-holdout slices of all 11 collections, repeats built per collection as before | one simulation per seed holding all 11 collections; its stream and eval slices are empty |
| Report | the stream slices, repeats built as before | one simulation per seed and collection, exactly as before |

The selection simulation is given no claim of the report slice. The split is by document group within each collection and uses no label. Each GPTCache cache is still built per seed, side and collection, so no cache holds labels of two sides or two collections. Only reviewer trust is shared, and only among the sim-holdout slices of one seed.

This was chosen over warming up on a slice that is neither side. The only such slice is eval, which would then no longer be unused for H-E, and a warm-up slice would still need all collections together to be long enough. The joint simulation uses no new data and is how H-B already builds its selection side.

One difference between the sides remains: reviewer trust is learned across collections on the selection side and within one collection on the report side. It affects which labels are released, equally for all four GPTCache arms, and it does not touch the report numbers.

## Selection rule

1. An arm is eligible if its stale-serve rate on the **selection** repeats is at most 0.01. If no arm is eligible, all four are.
2. Among eligible arms, the one with the lowest error rate on selection repeats that had a trusted label wins.
3. A tie goes to the first arm in the order listed under "Arms".

The chosen arm's error rate and stale-serve rate are then reported from the report slice. Its report stale-serve rate still decides whether it passes safety, by the unchanged bar of 0.01. An arm that was eligible on selection data and fails on report data stays the chosen arm and is reported as failing safety.

Changing report labels cannot change the chosen arm. There is one limit: if the report slice has no trusted label or no edited repeat at all, no arm has a value and H-E is `not run (not measured)` under addendum 3. That holds for all arms alike.

If no selection repeat has a trusted label, H-E is `not run (not measured)`. There is no fallback to another slice.

## Unchanged bars

Seeds 0 to 4; re-draw probability 0.5 and Zipf 1/rank; edit probability 0.2; primary metric and its unit, the repeat arrival; margin m = 0.005; stale-serve bar 0.01 for every arm, Lumen included; the claims texts of H-E; the `no signal` and `not measured` rules.

## Sample size

Report side: the same 28,754 repeats, of which 5,452 are edited, if the simulation is unchanged at the evaluated commit.

Selection side, counted with the engine on the sim-holdout slices alone (a count of labels, not of errors):

| Seed | Repeats | Repeats with a trusted label | Controls answered per reviewer: least, median, most |
| --- | --- | --- | --- |
| 0 | 2,029 | 245 | 69, 85, 105 |
| 1 | 1,824 | 298 | 69, 85, 96 |
| 2 | 1,792 | 105 | 75, 91, 100 |
| 3 | 1,861 | 211 | 54, 87, 101 |
| 4 | 1,908 | 251 | 66, 76, 97 |
| All | 9,414 | 1,110 | |

Every reviewer passes the 20-control minimum in every seed. AggreFact-CNN and Wice contribute no trusted-label repeat in any seed, so the choice rests on the other nine collections. The choice between two arms with close error rates is therefore noisy; a wrong choice makes the rival weaker than the best variant, never stronger, and this is stated with the result.

## Test

Unchanged: paired bootstrap, 10,000 draws, whole collections resampled with all their seeds together, one stratum, 11 clusters, percentile interval. H-E stays one of a family of nine at level 0.05 with Holm's procedure.

## Power

The unit that counts is the collection, so n is 11. Power depends on the true mean difference divided by the standard deviation of the per-collection differences, d. Simulated with 11 normal, equally weighted clusters, 1,000 datasets and 1,000 bootstrap draws each:

| d | Interval excludes zero, level 0.05 | Interval excludes zero, level 0.05 / 9 |
| --- | --- | --- |
| 0 (no difference) | 0.095 | 0.023 |
| 0.5 | 0.42 | 0.23 |
| 0.75 | 0.74 | 0.47 |
| 1.0 | 0.90 | 0.77 |
| 1.25 | 0.99 | 0.89 |
| 1.5 | 1.00 | 0.98 |

- At the strictest Holm level, 80% power needs a mean difference slightly larger than one between-collection standard deviation. A smaller true difference may well read as inconclusive.
- `matches` needs the 95% interval inside ±0.005, so roughly a between-collection standard deviation of at most 0.0085 (0.005 × √11 / 1.96).
- With 11 clusters the percentile interval is too narrow: with no true difference it excludes zero in 9.5% of datasets at nominal 5%, and in 2.3% at nominal 0.56%. The test is kept because it is the preregistered one, and this limit is reported with any `beats` or `trails`.

The between-collection spread is not known. It was not estimated from any H-E data.

## Reading the result

| Outcome | Rule, on the difference signed so that positive favours Lumen |
| --- | --- |
| beats | the interval at H-E's Holm level lies above 0; not allowed if Lumen fails safety and the chosen arm passes |
| trails | that interval lies below 0; not allowed if Lumen passes safety and the chosen arm fails |
| matches | neither, and the 95% interval lies inside ±0.005 |
| inconclusive | anything else |

Adding H-E's draws can move another comparison to a later Holm rank and so to a less strict level. The other comparisons are not rerun. Any word of theirs that changes in the new `VERDICT.md` is reported as an effect of the Holm rank, not as a new result.

## One run

- `capeval-linux` gets an option to run H-E alone. It uses the same steps, memory cap, environment and command as the full run's `memory` job. The other comparisons keep the files of run 50780878105.
- "Fixed commit" therefore holds per run: H-E's files record their own commit and run id, and the verdict header lists both commits.
- The run reads the AggreFact dev text once and adds one ledger line. No test or lock split is read.
- The first run that writes a GPTCache error rate is the result, whatever it says. There is no second read to improve it.
- A run that ends before `memory.json` holds any GPTCache error rate, for example through a lost runner or a failed install, may be dispatched again at the same commit. The failed run is named with the result. `not run (budget)` is a result, not such a failure.

## Outputs

The run also writes `memory-items.json`, with one entry per repeat on both sides: seed, collection, claim index, whether it was edited, whether a trusted label existed, and for each arm whether it served a remembered verdict and whether its answer was wrong. Lumen appears on the report side only, because nothing is selected for it. The file holds no claim or evidence text. The chosen arm, both error rates, the stale-serve rates, the difference and the interval can be recomputed from it.
