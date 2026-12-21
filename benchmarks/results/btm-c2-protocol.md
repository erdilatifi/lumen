# C2 protocol: the teacher's one dev-B read

Written on 2026-12-21, before any score of `btm-b4-teacher-s0` or of the four new noise seeds was seen. It fixes the details the preregistration leaves open and changes no rule.

## Rules that bind

From `docs/prereg/2026-12-13-beat-the-market.md`, P-B4 and the addenda of 2026-12-14 and 2026-12-15:

- **Teacher, dev-B:** average balanced accuracy at least 74.0, AUROC at least 0.812 (the addendum's 0.812 replaces P-B4's 0.80).
- **Floors, at the teacher's supported cut fitted on dev-A:** swaps at least 101 of 106, human labels at least 94 of 100.
- **Distil** only if all four hold. Otherwise B3's redesign is spent, so B4's one second data round applies (only if the error audit puts at least 40% of 100 sampled errors in one family), then one retrain; a second miss stops the track.
- **Noise tolerance:** P-B2's rule (the largest of 3% and 6% whose loss is under 0.5 points, else 2%) on the mean dev-B score of four seeds per rate; the binding tolerance is the lower of the two-seed (6%) and the four-seed figure. Below 4.52%, P-B3 fails.

Differences from the targets file (`docs/plans/2026-12-20-next-level-targets.md`, row C2), where the preregistration wins:

- P-B4 says each pass "also requires every floor in the common rules", which includes RAGTruth QA fit risk at most 0.05. The addendum's distil gate names only the swap and human-label floors, and the targets file moves the risk floor to C5. C2 does not measure it, and the teacher's P-B4 pass is reported as open on it.
- `floors.py` also requires a kappa of at least 0.60 on the human labels. That is not in the preregistration; it is reported, not used as a bar.

## What is run

- **Workflow:** `aggrefact`, dispatched once from this branch, `split=dev`, `max_per_subset=1000`, `seed=0`, all 11 subsets, `chunks=3`, `time_budget_minutes=165`. This is the draw of every B2 run: 3,835 dev-B claims.
- **Systems,** all built from `lumen@c81c265d090c27bbaa1bcb0dad9fac9d3146d8d8`, the engine of every B2 dev score, so the new seeds are comparable with seeds 0 and 1: `btm-b4-teacher-s0`, `btm-g-base-s2`, `btm-g-base-s3`, `btm-g-base-f3-s2`, `btm-g-base-f3-s3`, `btm-g-base-f6-s2`, `btm-g-base-f6-s3`. Each checkpoint is fetched by `fetch_checkpoint.py` from its kernel; the teacher is the INT8 `model.onnx` of `-r4`, checked against the pinned SHA-256 `b5e59055…acf80a`.
- **Metrics:** `benchmarks/train/btm/score_b2.py` over this run's shards together with the seed 0 and 1 shards of runs 49271871658 and 49417914727. Per checkpoint: the supported cut from `fit_rule` on dev-A, then dev-B average balanced accuracy and AUROC.
- **Recompute:** a separate script reads the teacher's per-claim scores and computes both headline numbers without `score_b2.py`, `ablation.py` or `absence_eval.py`. Both values are reported.
- **Floors:** `benchmarks/train/btm/floors.py btm-b4-teacher-s0 --cut <dev-A cut>`, on the laptop, only when no other heavy build runs there.

## Validity

- The read counts only if the teacher has a score for every one of the 3,835 dev-B claims with no error. The dev-A/dev-B partition is positional over scored claims, so a missing claim moves it. If any claim is missing, the result is inconclusive and reported as such; dev-B is not read again without the owner's decision.
- The read is logged once in `benchmarks/aggrefact/reads.jsonl`. The test split and every lock split stay unread.
