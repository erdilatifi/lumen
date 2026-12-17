# Re-ranker replay rule and the adapter arm's rehearsal (S6 and S7 review)

Fixed on 2026-12-17, before the CI run of this pull request. It adds to `docs/prereg/2026-12-15-learn-sim.md` and its S6 and S7 addenda. A later change is a new dated addendum, never an edit.

## What changed in the code, and why

The S6 gate let a candidate pass when the count of confirmed evidence within the first k chunks did not drop and a McNemar test over discordant (query, chunk) pairs gave p below 0.025. It had three faults (design 6.10): no Thresholdout and no query budget, so a fixed set was re-tested every night; confirmed evidence only on chunks inside the context, so the champion already held nearly all of it; and G3 at the cut plus margin while Ask decides at the recorded cut.

The replay is now a pair-order test. Each query contributes the pairs (confirmed relevant chunk, shown chunk that no label confirms) of the same tier. A query is won when the candidate orders more of its pairs correctly than the champion, lost when fewer. Passing needs a one-sided sign test over won and lost queries with p below delta / 2 = 0.025 and a gain, read through Thresholdout (threshold 0.02, noise 0.01) on the training and holdout queries, above 0. Replay spends one holdout query. The recall figures stay in the report as before.

## What the learn-sim run must show

Rules fixed now, not adjusted after a number is seen:

1. L1 (`noexplore` fits exactly the weights of `explicit`) is unchanged, since fitting did not change.
2. L2 (G3 refuses every candidate because the noise floor 0.055 exceeds alpha 0.05, so `none` is served) is unchanged.
3. Reported without a bar: the replay pass count per arm out of 55 collection-seeds, and the recall and risk columns, which the change does not touch and must reproduce.

No threshold of any gate changes with the new count.

## Rehearsal in the adapter arm

`lumen-lab learnsim s7` now takes `--pack` and `--fisher`, which the `rehearsal` job of `learnsim-linux.yml` builds from the extractive construction (no model, no gated text). The H2, H3, H5 and H9 bars of the S7 addendum apply unchanged. The committed S7 results come from the trusted-labels-only learner; a rerun with rehearsal is reported beside them and does not replace them unless it is run in full (all modes, seeds 0 to 4) on the same commit as its files.
