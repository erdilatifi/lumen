# C2b: a second teacher attempt on a mixed dev sample

Fixed on 2026-12-21, before any C2b checkpoint exists and before any claim of the C2b measure set is scored. The owner decided on 2026-12-21 to make one new attempt at the C2 teacher bar after the C2 miss (run 50700329918) and to measure it on the mixed set described below.

## Bar (unchanged from C2)

At the supported cut fitted on the C2b fit set, on the C2b measure set:

- average balanced accuracy over the 11 subsets **≥ 74.0**;
- average AUROC over the 11 subsets **≥ 0.812**;
- swaps caught **≥ 101 of 106**;
- human labels agreed **≥ 94 of 100**.

All four must hold. The bar, the metrics (macro mean over subsets, as in `recompute_c2.py`) and the floors files do not move after this file is pushed. RAGTruth release risk stays with C5, as in C2.

## Why the measure set is mixed

Every dev read since 2026-12-08 scored the first 1,000 claims of `random.Random(0).shuffle` per subset (`run.py sample`, `max_per_subset=1000`, seed 0). CNN (459 dev claims), XSum (777) and WiCE (349) are therefore fully read, and ClaimVerify has 93 unread claims. A fresh 11-subset sample does not exist in dev. The test split and the lock splits stay unread.

## Sets

Indices `i` are positions within a subset of the pinned dev parquet (`lytang/LLM-AggreFact@981dfd0b`), as in every shard.

- **Measure set.**
  - MediaS, MeetB, Reveal, FactCheck-GPT, ExpertQA, LFQA, RAGTruth: the pool is `order[1000:]` of `random.Random(0).shuffle(range(n))`, minus the claims of the Decido-1 check (`teacher.py draw`: `random.Random(4)`, 300 claims spread over the sorted subsets). From the pool, per class, the first 400 of `random.Random(2026_12_21).shuffle` of the pool's claims of that class (all of them if fewer).
  - CNN, XSum, WiCE, ClaimVerify: the C2 dev-A claims (the 60% fit side of `absence_eval.split` over the 1,000-draw), 1,550 claims. They were never used to measure the teacher; they were used to fit its cut, and earlier pipelines fitted rules on them. This is the one way the measure set is not fresh.
  - Expected size about 6,050 claims. Estimate, binomial per cell at the teacher's C2 rates moved to 74.5: SE 0.71 points, power 0.76 at a true 74.5, 0.92 at 75.0.
- **Fit set.** The C2 draw minus the measure-set claims of CNN, XSum, WiCE and ClaimVerify: 8,035 claims (all of the old dev-B, plus old dev-A of the other seven subsets). The cut and the pilot gate use only this set.
- The draw is made by a script committed before it runs; it writes only `(subset, i, label)` triples, and the labels are used only to stratify. No score of a measure-set claim is produced before the single read.

## Pipeline

Unchanged from C2: the lumen engine at `c81c265d090c27bbaa1bcb0dad9fac9d3146d8d8`, three premise sentences with the gated fallback, max over premises, **min over claim sentences**, INT8 ONNX.

Soft-min over claim sentences was considered and dropped before this file: on C2 dev-A, 5,490 of 5,750 claims have one sentence, and a 2-fold cross-fit (40 repeats) gave soft-min (logit, b = 1) −0.04 points against min (fold range −0.67 to +0.67). Measured, dev-A only.

## Training change

One change against the C2 teacher (`btm-b4-teacher-s0`): a **three-way head**.

- SNLI, MultiNLI and VitaminC keep their three labels (entailment or SUPPORTS; neutral or NOT ENOUGH INFO; contradiction or REFUTES) and are trained with cross-entropy over three classes.
- Open-Jev and the B3 items, which are binary, are trained on the entailment probability: binary cross-entropy of `p_entail` against the label.
- The exported ONNX keeps the two-logit interface `[log(1 - p_entail), log(p_entail)]`, so the engine is unchanged.
- Everything else is as in C2: the same data, caps, repeats, overlap filters, `deberta-v3-large`, seed 0, schedule and steps.

No new training data is generated, so no new label check is needed; the B3 check (4/200, upper bound 4.52%) still covers the B3 items. The expected gain is a **hypothesis**: separating "not stated" from "contradicted" may help the extrinsic and partial families (25 of the 100 audited errors), and nothing on dev measures it yet.

## Pilot gate (before the large teacher)

To avoid spending a week of free quota on a change that does nothing:

1. Train `deberta-v3-base` with the three-way head at seeds 0 and 1 (`btm-c2b-base-s0`, `-s1`), otherwise as arm G base.
2. Score them on the **fit set only** (the scoring run is given the fit-set index list; no measure-set claim is scored).
3. Compare macro AUROC on the old dev-B against the four arm G base seeds already scored there (C2 report: mean 0.7341).
4. Go if the two-seed mean is at least **0.7441** (+0.010). Otherwise stop: C2b ends with no candidate, the large teacher is not trained, and that is reported.

## The read

- Train `btm-c2b-teacher-s0` (`deberta-v3-large`, three-way head) on free Kaggle only, through `lumen-train`.
- Score it once on the fit set and the measure set together in one `aggrefact` run, with the fit and measure index lists committed beforehand.
- Fit the supported cut with `fit_rule` on the fit set; apply it unchanged to the measure set. Report macro BA and macro AUROC with `score_b2.py`, and recompute both with an independent script, as in C2.
- Floors: `floors.py btm-c2b-teacher-s0 --cut <fit cut>`.
- The read is valid only if every measure-set claim has a score with no error; otherwise it is inconclusive and not repeated without the owner.
- One entry in `benchmarks/aggrefact/reads.jsonl`. The result is committed with its run id whatever it says.

## After

- Pass: distillation (C3) may start under the existing rules.
- Miss or pilot stop: the C2 track stops and goes back to the owner. No further attempt on this measure set.
