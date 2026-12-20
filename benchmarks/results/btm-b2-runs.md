# B2 distillation probe

Research checkpoints only; none ships. Small, base and ModernBERT-base students, two seeds each, scored on the AggreFact dev split: the supported cut is fitted on dev-A and every number below is from the 3,835 dev-B claims. Runs 49271871658, 49386897666 and 49417914727, logged in `benchmarks/aggrefact/reads.jsonl`. B2's large arms have not run, so B2's size ceiling is still open; the B4 teacher below is a different run.

Teacher check: Decido-1 scored 80.5 on 300 dev claims, 95% interval 73.58 to 86.51, which contains 78.5 ([btm-b2-teacher-check.json](btm-b2-teacher-check.json)).

## Keep rule P-B2

| group | dev-B average balanced accuracy | AUROC |
| --- | ---: | ---: |
| g-base | 68.28 | 0.7341 |
| g-base-f3 | 68.53 | 0.7410 |
| g-base-f6 | 68.41 | 0.7450 |
| g-modernbert | 67.26 | 0.7314 |
| g-small | 68.14 | 0.7360 |
| t-base | 68.95 | 0.7605 |
| t-modernbert | 67.43 | 0.7503 |
| t-small | 67.47 | 0.7448 |

Arm T minus arm G, two-seed means, paired interval:

| size | points | 95% interval |
| --- | ---: | ---: |
| small | -0.67 | -1.94 to +0.55 |
| base | +0.67 | -0.86 to +2.17 |
| modernbert | +0.18 | -1.31 to +1.72 |

- **Recipe for B4:** neither arm beats the other by 1.0 point at base size, so P-B2 picks a mix. It applies to research models only; shipped models use arm G, by the owner's decision.
- **Noise tolerance for B3:** 6%. With 3% of arm G's labels flipped the loss was -0.24 points (a small gain; interval -1.09 to +0.60), and with 6% it was -0.13 (-1.08 to +0.83), both under 0.5. The flips cost nothing measurable, but the intervals reach past 0.5 points and two seeds of one setup differ by up to 1.4, so two seeds cannot resolve a 0.5-point loss. The rule reads the point loss, so the 6% row applies.
- **Warning threshold:** the best base run is 69.61, above 68.0.
- **Hypothesis:** not met. It expected 70.6 at base size; arm T base is 68.95 and arm G base 68.28, and arm T's lead is inside its interval.

## Runs

| run | dev-B average balanced accuracy | AUROC | supported cut | INT8 Spearman | INT8 largest gap |
| --- | ---: | ---: | ---: | ---: | ---: |
| btm-g-base-f3-s0 | 68.92 | 0.7409 | 0.7264 | 0.9936 | 0.260 |
| btm-g-base-f3-s1 | 68.13 | 0.7410 | 0.6968 | 0.9932 | 0.400 |
| btm-g-base-f6-s0 | 68.65 | 0.7461 | 0.6946 | 0.9924 | 0.276 |
| btm-g-base-f6-s1 | 68.18 | 0.7440 | 0.6740 | 0.9936 | 0.251 |
| btm-g-base-s0 | 68.60 | 0.7332 | 0.6637 | 0.9927 | 0.183 |
| btm-g-base-s1 | 67.96 | 0.7349 | 0.5649 | 0.9954 | 0.229 |
| btm-g-modernbert-s0 | 66.67 | 0.7227 | 0.7704 | 0.9988 | 0.213 |
| btm-g-modernbert-s1 | 67.85 | 0.7400 | 0.6616 | 0.9985 | 0.051 |
| btm-g-small-s0 | 68.41 | 0.7405 | 0.7263 | 0.9970 | 0.181 |
| btm-g-small-s1 | 67.88 | 0.7316 | 0.6995 | 0.9976 | 0.180 |
| btm-t-base-s0 | 69.61 | 0.7633 | 0.4213 | 0.9955 | 0.412 |
| btm-t-base-s1 | 68.29 | 0.7576 | 0.4699 | 0.9944 | 0.237 |
| btm-t-modernbert-s0 | 66.72 | 0.7478 | 0.4283 | 0.9987 | 0.106 |
| btm-t-modernbert-s1 | 68.15 | 0.7529 | 0.5099 | 0.9990 | 0.111 |
| btm-t-small-s0 | 68.07 | 0.7466 | 0.3049 | 0.9981 | 0.109 |
| btm-t-small-s1 | 66.88 | 0.7430 | 0.2404 | 0.9983 | 0.164 |

INT8 parity is on 136 validation pairs. Every run meets P-B9's Spearman floor of 0.99; the largest gap runs from 0.051 to 0.412, so P-B9's limit of 0.03 is not met and the export needs work before a tier ships.

Floor checks of the first arm G checkpoints: [btm-b2-floors.md](btm-b2-floors.md). Kaggle GPU quota used by 2026-12-15: 25.11 of 30 hours for the week, all stages together.

## B4 teacher and noise seeds

Status on 2026-12-20, read from the Kaggle logs; nothing below has been scored. Data, seed 0 for both mixes: the teacher (arm B4) trains on SNLI, MultiNLI, VitaminC, Open-Jev without WANLI and `customer-control`, and all the redesigned B3 items with gold labels, 320,806 pairs. The noise-seed runs (arm G) train on the same sources with only the positive, swap and negation B3 items, 314,518 pairs.

| run | kernel | state |
| --- | --- | --- |
| `btm-b4-teacher-s0` (`deberta-v3-large`) | `lumen-btm-b4-teacher`, then `-r2` | paused at step 18,755 of 23,590; resumed in `-r3` |
| `btm-g-base-s2`, `btm-g-base-s3` | `lumen-btm-b4-teacher` | finished |
| `btm-g-base-f3-s2` | `lumen-btm-b4-teacher-r2` | finished |
| `btm-g-base-f3-s3` | `lumen-btm-b4-teacher-r2` | paused at step 5,093 of 12,642; resumed in `-r3` |
| `btm-g-base-f6-s2`, `btm-g-base-f6-s3` | none yet | start from step 0 in `-r3` |

The two paused states were saved without the random state, so dropout after the resume differs from an uninterrupted run; data order, optimiser, schedule and gradient scaler are restored, and the plan hash must match. No hash of either state was recorded when it was saved. The first hashes are the ones `-r3` printed when it loaded them, and in both runs the plan hash stored in the state matched the rebuilt plan:

| run | state SHA-256 | plan hash | resumed at |
| --- | --- | --- | --- |
| `btm-b4-teacher-s0` | `a21407a9325005eca37b5adf7bb15c99ebbf623f3745abb28efa980838fb4012` | `9ea303ba4ef3c77b095fbcfeb6dfb0a9772834dc6912515fa1bce9fdb5c01578` | 18,755 of 23,590 |
| `btm-g-base-f3-s3` | `27eecab6ed88a70b1ff3c09de98848adebf3179b90418efcf6f2826583a9dc11` | `327cdb7bdacc819d1aa188c5528cae4e0b4b650a66ee91cccf974342d464ce20` | 5,093 of 12,642 |

Loss check on the teacher's resume, batches scored without dropout beside the loss logged in training: step 16000 0.060 (0.035), step 17000 0.004 (0.010), step 18000 0.297 (0.401). It is printed only; no pass rule was preregistered for it.
