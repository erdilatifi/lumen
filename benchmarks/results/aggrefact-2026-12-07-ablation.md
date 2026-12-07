# LLM-AggreFact dev-split ablations for the verifier (M57)

Every choice below was made on the **dev** split of LLM-AggreFact (revision `981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4`), never on test. Up to 1,000 claims per subset drawn with seed 0, 9,585 claims in all, each scored by every variant. Label type: measured against the benchmark's human labels. Per-subset figures and 95% bootstrap intervals of each change: `benchmarks/results/aggrefact-dev-ablation-runs.md` and `.json`, made by `benchmarks/aggrefact/ablation.py`.

Each variant is one commit, built from source by the `aggrefact` workflow (`lumen@<ref>`) and scored on GitHub-hosted 4-CPU runners in runs 47878411449, 47880566179, 47886031400 and 47891015689. Latency compares variants within a run only; runners differ in CPU model.

## Rules fixed before reading the later runs

Written down before run 47886031400 was read:

- Margin: the largest value on the grid 0.45, 0.35, 0.25, 0.15, 0.10, 0.05, 0 whose dev average balanced accuracy is within 0.5 points of the best value for the chosen configuration.
- A code change is kept if it adds at least 0.5 points of average balanced accuracy, or at least 0.005 AUROC without losing balanced accuracy, and the p50 per claim stays below HHEM's test p50 (0.73 s).

## Results, one change at a time

Average of 11 subsets. AUROC uses each claim's lowest sentence score. Margins other than the shipped 0.45 are replayed offline from each sentence's recorded verdict, score and reasons; a real build at margin 0.25 scored 67.3 against 67.4 replayed.

| Change | Compared with | Balanced accuracy | AUROC | p50 ms | Decision |
| --- | --- | --- | --- | --- | --- |
| `main` (M54), baseline | | 61.3 | 0.716 | 120 | |
| 1. Whole document in overlapping chunks of 1,500 characters, best 2 kept, read when no sentence is decisive | `main` | 61.7 (+0.4) | 0.726 (+0.010) | 476 | kept: AUROC rule |
| 1b. Same, but read only below the supported threshold | 1 | 61.4 (-0.3) | 0.725 | 365 | dropped |
| 2. Premise selection ceiling: score every sentence (up to 64) instead of the 3 closest | 1 with `nli-deberta-v3-small` | 65.0 (+0.1) | 0.729 (+0.001) | 1,065 | dropped: no selector can beat scoring every sentence, so an embedder or reranker cannot help here |
| 3a. Guard: no contradiction pre-check and no swap or negation guard | 1 | 61.9 (+0.2) | 0.735 (+0.009) | 431 | not shipped: these guards catch swapped numbers, names and negations, a feature with its own claims |
| 3b. Guard: no downgrade for unmatched tokens | 1 | 62.3 (+0.6) | 0.726 | 531 | not shipped, same reason |
| 3c. Uncertain margin 0.45 to 0.05 (rule above) | 1 | 66.2 (+4.5) | unchanged | unchanged | **kept** |
| 3d. All-sentences rule replaced by 75% or 50% of sentences | 1 | at most -0.1 at every margin | | | dropped |
| 4. Per-call overhead of the sidecar (an exact-quote request, no model) | | | | 0.1 | nothing to remove |
| 5a. `nli-deberta-v3-small` as the verifier | `main` | 63.7 (+2.5) | 0.717 (+0.001) | 154 | measured; default not switched, see below |
| 5b. Chunks with `nli-deberta-v3-small` | 5a | 64.9 (+1.2) | 0.728 (+0.011) | 500 | as 5a |
| 5c. 5b at margin 0.25 (its rule value) | 5b | 67.3 (+2.4) | 0.727 | 381 | as 5a |
| 5d. Shipped code at `assurance: "high"` (uncertain band sent to small), margin 0.45 | 1 | 63.7 (+2.0) | 0.727 | 392 | published as an option |

## Shipped

Change 1 and change 3c: the whole document is read in overlapping chunks when no single sentence or window is decisive, and the NLI uncertain margin is 0.05. Dev average 66.2 against 61.3 for `main`.

## What was not shipped and why

- **A stronger checkpoint.** Candidates were checked the way ADR 0019 checks models, licence and training data together: MiniCheck-RoBERTa-L and MiniCheck-DeBERTa-v3-L are MIT but trained on ANLI (CC BY-NC 4.0) and have no published ONNX files; `tasksource/deberta-small-long-nli` is Apache-2.0 but lists about 600 training sets whose terms cannot all be checked, among them `tasksource/wice`, the source of the WiCE subset; MoritzLaurer's `*-zeroshot-v2.0-c` models use commercial data but only `roberta-large` has ONNX weights, 1.4 GB at fp32. `nli-deberta-v3-small`, already recorded in ADR 0019, is the one clean step up. It adds 1.1 to 2.5 points on dev, but ADR 0012 chose xsmall because it agreed better with this project's own human labels (κ 0.70 against 0.66 on construction labels), and switching the default also changes the `high` cascade, which escalates xsmall to small. That trade is the owner's; it is measured here so it can be made.
- **Batching chunks.** Chunks are scored one pair per call, as every premise has been since M54, so scores do not depend on batch composition and INT8 weights stay in use. Batching would need fp32 weights (INT8 scores move with padding), which are slower per pair on these CPUs.

## Reading

- The margin is the largest single lever: at 0.45 a sentence needed an entailment score of 0.95 to pass, so most correct sentences were reported `uncertain`. The 0.45 value rested on 4 labelled rows (claim 18).
- Reading the whole document helps ranking more than accuracy at the default threshold, and costs time on long documents.
- Most remaining false rejections are sentences that no passage entails above 0.2 at all: a model limit, not a reading limit, as the premise ceiling shows.
