# Grounding stage 6: two-sided certified abstention

Fixed on 2026-12-08, before any threshold was fitted. Source: stage 6 of the grounding plan.

## Data and split

- LLM-AggreFact dev, one probe run, `--max-per-subset 1000 --seed 0`. dev-A is 60% of each subset (seed 0), dev-B the rest.
- LLM-AggreFact test: one run of the same system with the thresholds frozen, logged in `benchmarks/aggrefact/reads.jsonl`. No second read.

## Signals

- If stage 5 kept the combiner, its calibrated probability p is used: p for the supported side, 1 - p for the unsupported side.
- Otherwise one signal per side, the one that decides the most dev-A claims at the bound below with no strata:
  - supported side: `score`, `cover_score`, `atom_score`, `mean_sentence`;
  - unsupported side: one minus `score`, one minus `atom_score`, one minus `mean_sentence`, `novel_mass`.

## Strata

Computable at run time: the claim holds a number or a name (yes, no) × sentences (one, more) × words (under 25, 25 or more). A stratum with fewer than 300 dev-A claims is merged, dropping the length dimension first, then the sentence dimension.

## Thresholds

- Per side and stratum: fixed sequence from strict to loose. Candidates release the 100, 125, 150, ... highest claims of the stratum on dev-A.
- A candidate passes if the one-sided Clopper-Pearson upper bound (delta 0.05) of its error is at most 0.05. The sequence stops at the first failure. No passing candidate means the side never decides in that stratum.
- A claim that passes both sides is left undecided.

## Check and decision

- On dev-B, the error of each side in each stratum must not exceed its dev-A bound. A stratum that fails is merged by the order above and refitted. Alpha does not change.
- The guarantee is per side and stratum (delta 0.05 each), not simultaneous; the simultaneous version (delta divided by the number of cells) is reported beside it.
- Test: coverage per side and total, accuracy on decided claims with Clopper-Pearson intervals, per subset and stratum, and average balanced accuracy of the product verdict.
- If test coverage at certified 95% is below 15%, stage 8 is the priority.
- AggreFact cut-offs are not shipped as product defaults.

## One variant, fixed on 2026-12-08 after the first dev result and before it was run

The registered design holds on dev-B and decides 2.0% of it, all on the supported side. Variant:

- the signal is the combiner's raw logistic output (no isotonic step, so no ties), p for supported and 1 - p for unsupported;
- no strata.

Thresholds, bound, alpha and delta are unchanged. The test split is read with the variant only if its dev-B error is within its dev-A bound on every side that decides and it decides more of dev-B than the registered design; otherwise with the registered design. Whichever is read, dev-B has then been used to choose, so only the test result is an independent check.
