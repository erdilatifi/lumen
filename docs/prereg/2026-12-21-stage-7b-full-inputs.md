# Preregistration: Stage 7b, the adapter arm on full inputs (learn-sim H2 and H5)

Written on 2026-12-21, before any harness code for this retest and before any score of the adapter arm on full inputs. It adds to `2026-12-15-learn-sim.md`; that file and its recorded results stay as they are.

## Rows rerun

Rows 12 (H2) and 14 (H5) of the backfill table in `docs/plans/2026-12-21-stage-7-design.md` section 8, which become `E0012` and `E0014` of `benchmarks/experiments.jsonl`. Both are `rejected`: run 49890512010, code `7fe9912`, `l1+l3` minus `l1-base` of -2.62 BAcc points for H2, and 54 of 55 collection-seeds above the risk cap for H5. Rows 13 (H3) and 15 (H8) are not rerun here.

## Why a retest

The recorded arm read one window of at most 180 words of each document (`learnsim/s7.py`, `premise_of`), and the tokenizer then cut the pair at 256 tokens (`adapter/model.py`, `TRAIN_TOKENS`). Text outside that window never reached the model. The one change tested here is that the whole document reaches it.

## Hypotheses

- **H2.** With all trusted labels, mean eval BAcc over collections and seeds of `l1+l3` minus `l1-base`, both on full inputs, is at least 1.0 point. This is the recorded bar, unchanged.
- **H5.** With 25% T3 adversaries targeting the first collection, no collection-seed has `l1+l3` eval false-support risk above 0.05, and the mean BAcc of `l1+l3` is at or above `none`. This is the recorded bar, unchanged.

## Full-input handling

- A document is cut into consecutive windows that do not overlap, at sentence ends. A window takes as many sentences as fit, with the claim and the special tokens, in 512 tokens of the pinned tokenizer. A sentence that does not fit alone is cut between words, and a word that does not fit alone is cut between characters. Every part of the document is in exactly one window and the tokenizer cuts nothing. A pair longer than 512 tokens stops the run.
- 512 tokens is the maximum input length of the pinned base checker and the export length of the product (`adapter/export.py`, `MAX_TOKENS`).
- A claim that leaves fewer than 32 tokens for the document gets score 0 (not supported) in every arm that uses the base checker, is left out of training, and the count is reported.
- A claim's score is the highest probability of `supported` over its windows.
- Training (mode `head`) picks, for each labelled claim, the window with the highest supported log-odds under the head as it is at that step, and applies the loss to that window alone.
- Limit, stated in advance: evidence spread over two windows is not combined, and a claim with more windows has more chances to be scored as supported. The second point applies to the adapter arm and to its rival alike.
- Memory limit: 2.0e9 bytes peak resident memory for the process, the recorded budget of the L3 arm. Window representations are computed in batches of 8. If the run exceeds the limit, H2 and H5 cannot be recorded as a win.

## Arms

All arms see the same claims, the same trusted labels (the simulation of `2026-12-15-learn-sim.md` with the labeller cap of `2026-12-17-labeller-cap.md`), budget `all`, and the same failure rules.

- `none`: the recorded verdict.
- `l1-recorded`: the S5 recipe on the recorded score.
- `l1-base`: the S5 recipe on the untrained head's score on full inputs. This is the rival of H2.
- `l3`: the trained head at 0.5.
- `l1+l3`: the S5 recipe on the trained head's score on full inputs.

`none` and `l1-recorded` come from the shipped checker and do not depend on the adapter's input handling. The learner is the recorded one: the shipped trainer's defaults (3 epochs, batch 8, learning rate 2e-4, `gamma` 1.0, `mu` 1.0, `nu` 0.01), one adapter per seed over the trusted labels of all collections, hard labels of weight 1, no rehearsal pack and no Fisher file. The differences from the recorded arm are the input handling above and the pipeline changes made since that run (the labeller cap). No one-window arm is run again; the recorded numbers and the run with the cap (49995409362) are cited beside the new ones.

## Data and splits

The committed dev shards of `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards`, 11 subsets, 9585 claims. Text comes from the dev file of the pinned dataset revision, read on CI only and checked against each shard record; no text is committed or uploaded. Each subset is split by document-length group into stream 60%, sim-holdout 20% and eval 20% with seeds 0 to 4, as recorded. Training rows come from released trusted labels of the stream only. Eval claims are scored once for the report and choose nothing: no window size, setting, threshold or epoch count is picked from them. No test or lock split is read.

## Sample size and power

The unit of the H2 test is the collection (subset): 11 units, each the mean over the 5 seeds of `l1+l3` minus `l1-base`. Seeds reshuffle the same claims, so they are not counted as independent units. The sample size is fixed by the data and cannot be raised.

Power was computed before this run from the recorded one-window per-collection differences (`linux-s7.json`): -8.71, 4.94, -0.41, -0.31, 1.25, 1.44, -6.92, -8.53, -3.78, -8.06, 0.28 (mean -2.62, standard deviation 4.78). For each assumed true effect, 1000 samples of 11 were drawn with replacement from these values moved to have that mean (Python `random.Random(0)`), and the decision rule below was applied.

| True effect, BAcc points | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Chance of a win | 0.02 | 0.10 | 0.22 | 0.45 | 0.72 | 0.86 | 1.00 |

This test has little power against a gain near the 1.0-point bar. A result that is not a win is weak evidence against a small gain. The spread on full inputs may differ from the recorded one.

## Exact test and decision rule

H2: exact paired sign-flip test over the 11 collection differences, all 2048 sign patterns, statistic the mean difference. The one-sided p for a gain is the share of patterns whose mean is at or above the observed one; for a loss, at or below it. Let D be the mean over collection-seeds of `l1+l3` minus `l1-base`.

- **Win:** D at least 1.0 and the gain p below 0.025. H2 passes only on a win. This keeps the recorded bar and adds a significance condition.
- **Loss:** D at most -1.0 and the loss p below 0.025.
- **Tie:** anything else.

H5 is a safety bar with no sampling test.

- **Win:** no collection-seed of `l1+l3` above 0.05 and mean BAcc of `l1+l3` at or above `none`. H5 passes only on a win.
- **Loss:** at least one collection-seed above 0.05.
- **Tie:** the cap holds everywhere but mean BAcc of `l1+l3` is below `none`.

One hypothesis has a significance test, so no correction for more than one test is applied. The difference of `l1+l3` against `l1-recorded`, the numbers over the cap for each arm, the windows per claim and the per-collection values are reported with no bar. The bar in H5 is not expected to be easy: the shipped verdicts are over the cap in 43 of 55 recorded collection-seeds.

## One read

One scored run: `lumen-lab learnsim s7b`, seeds 0 to 4, on Linux CI, on the free runner, after an independent review of this file and of the code. No redesign after the result. The run saves every item's scores and verdicts (no text), and H2 and H5 are recomputed from those files; a mismatch with the run's summary voids the summary, not the item files.

A run that stops before writing its item files, for a reason outside the code (runner loss, download failure), is dispatched again. A code defect found by a failing check is fixed, recorded in a dated addendum here, and the whole set is rerun. A collection-seed with no defined BAcc in any arm makes H2 inconclusive.

## The log

Before the scored run the workflow runs `lumen-lab experiments check` on the config of this retest. This section names the rows that the check is expected to report as repeats: `E0012` and `E0014`. The PR that commits the result adds one row:

- H2 loss, or a tie with D below 1.0: `rejected`.
- H2 tie with D at least 1.0: `inconclusive`.
- H2 win: `inconclusive`, with the reason that the bar is met. Nothing is promoted, because G3 refuses every adapter in this version.
