# Whole chunks against three sentences (E0)

**Result: fail.** The rule in [the preregistration](../../../docs/prereg/2026-12-30-whole-chunk-evidence.md) needs a gain of 0.02 in dev-B AUROC for both checkers. Neither reaches it.

| Checker | Evidence | AUROC | Balanced accuracy | Time per claim, median / p95 |
| --- | --- | --- | --- | --- |
| `btm-g-base-s0` | three sentences | 0.7444 | 69.25 | 385 / 2,717 ms |
| `btm-g-base-s0` | whole chunks | 0.7532 | 69.56 | 425 / 1,953 ms |
| `minicheck-roberta-large` | three sentences | 0.7860 | 70.39 | 2,567 / 11,971 ms |
| `minicheck-roberta-large` | whole chunks | 0.7993 | 71.31 | 1,486 / 6,771 ms |

| Checker | AUROC gain | 95% interval |
| --- | --- | --- |
| `btm-g-base-s0` | 0.0087 | -0.0099 to 0.0275 |
| `minicheck-roberta-large` | 0.0133 | -0.0008 to 0.0277 |

Scores are on the 3,835 dev-B claims, with thresholds fitted on dev-A. Times cover all 9,585 claims on shared CI machines. [scores.json](scores.json) holds the per-subset rates and the floor counts.

| Checker | Evidence | Swaps right, of 106 | Human labels right, of 100 |
| --- | --- | --- | --- |
| `btm-g-base-s0` | three sentences | 95 | 88 |
| `btm-g-base-s0` | whole chunks | 77 | 83 |
| `minicheck-roberta-large` | three sentences | 98 | 88 |
| `minicheck-roberta-large` | whole chunks | 98 | 91 |

These counts compare the raw score with the dev-A threshold. No arm reaches the product's floors of 101 and 94. Whole chunks cost our student 18 swaps, so a model trained for this input must be checked on them.

**What it suggests.** MiniCheck, trained on document chunks, is 0.04 to 0.05 AUROC ahead of our base student with either input. The two also differ in size and architecture, so this does not prove that the training data is the cause. As the rule says, better training data comes before a new input format.

MiniCheck was used for research only and is not shipped. The product does not change.
