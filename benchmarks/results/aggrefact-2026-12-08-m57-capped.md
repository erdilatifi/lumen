# LLM-AggreFact head-to-head

Label type: measured against the benchmark's human labels. Runs 47796055456, 47850252289, 47912281515, 47998353616 on GitHub-hosted runners such as Linux-7.0.0-1020-azure-x86_64-with-glibc2.43, AMD EPYC 7763 64-Core Processor, 4 logical CPUs, 15983 MB RAM, runner image 20261129.15.1. Test split, seed 0, at most 1000 claims per subset drawn at random; every system scores the same claims.

## Balanced accuracy per subset (percent, 95% bootstrap interval)

| Subset | n | Lumen verifier | Lumen M57 at margin 0.05 | Lumen 0.1.2, before | HHEM-2.1-Open | MiniCheck-RoBERTa-L | MiniCheck-Flan-T5-L |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 558 of 558 | 55.5 [50.2, 59.9] | 58.5 [53.1, 63.2] | 54.9 [50.9, 58.4] | 62.9 [56.7, 68.7] | 63.7 [57.2, 70.6] | 69.9 [63.1, 76.5] |
| AggreFact-XSum | 558 of 558 | 55.9 [54.0, 58.1] | 58.0 [55.7, 60.3] | 54.2 [52.5, 56.1] | 70.6 [67.0, 74.1] | 70.8 [66.9, 74.8] | 74.3 [70.6, 78.0] |
| ClaimVerify | 1000 of 1088 | 70.1 [67.4, 72.8] | 70.1 [67.2, 73.2] | 69.2 [66.8, 71.6] | 74.0 [70.8, 77.1] | 77.1 [73.9, 80.0] | 75.0 [71.8, 78.0] |
| ExpertQA | 1000 of 3702 | 53.7 [50.9, 56.4] | 54.2 [51.0, 57.5] | 53.5 [51.4, 55.6] | 58.7 [54.8, 63.1] | 58.0 [54.4, 61.4] | 61.3 [57.7, 65.3] |
| FactCheck-GPT | 1000 of 1566 | 67.8 [64.6, 71.1] | 70.9 [67.6, 74.3] | 62.5 [59.6, 65.8] | 71.5 [68.1, 74.9] | 73.1 [69.9, 76.4] | 72.7 [69.4, 76.1] |
| Lfqa | 1000 of 1911 | 75.9 [73.6, 78.3] | 78.5 [76.1, 80.8] | 74.2 [72.0, 76.3] | 83.1 [80.7, 85.5] | 84.4 [82.0, 86.5] | 84.4 [82.4, 86.8] |
| RAGTruth | 1000 of 16371 | 64.5 [60.5, 68.1] | 64.7 [60.1, 69.4] | 62.5 [59.6, 65.0] | 66.8 [61.3, 73.0] | 72.8 [67.5, 78.0] | 70.8 [65.4, 75.8] |
| Reveal | 1000 of 1710 | 84.6 [81.8, 87.5] | 84.1 [81.2, 87.0] | 82.2 [79.2, 85.3] | 86.2 [84.2, 88.1] | 89.4 [87.7, 91.3] | 86.7 [84.5, 88.8] |
| TofuEval-MediaS | 726 of 726 | 64.8 [61.4, 68.3] | 66.6 [62.9, 70.3] | 61.7 [58.8, 64.8] | 67.9 [64.1, 71.8] | 71.9 [67.8, 75.9] | 73.6 [69.5, 77.5] |
| TofuEval-MeetB | 772 of 772 | 67.2 [63.4, 70.5] | 69.9 [66.1, 73.6] | 63.1 [59.7, 66.2] | 72.1 [67.9, 76.2] | 75.9 [72.0, 80.1] | 77.3 [73.3, 81.2] |
| Wice | 358 of 358 | 59.3 [55.5, 63.4] | 63.2 [59.0, 67.3] | 57.5 [54.1, 61.4] | 76.8 [71.5, 81.6] | 67.6 [62.5, 72.8] | 72.4 [67.2, 77.6] |
| **Average of subsets** | | 65.4 | 67.1 | 63.2 | 71.9 | 73.2 | 74.4 |

## Lumen minus each other system, per subset (points of balanced accuracy, paired 95% interval)

| Subset | Lumen M57 at margin 0.05 | Lumen 0.1.2, before | HHEM-2.1-Open | MiniCheck-RoBERTa-L | MiniCheck-Flan-T5-L |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | -2.9 [-4.8, -0.4] | +0.7 [-2.9, 3.6] | -7.4 [-14.7, -0.5] | -8.2 [-16.3, -0.5] | -14.4 [-21.9, -6.7] |
| AggreFact-XSum | -2.1 [-3.4, -0.9] | +1.7 [0.6, 3.1] | -14.6 [-18.4, -10.8] | -14.8 [-18.8, -10.7] | -18.3 [-22.2, -14.5] |
| ClaimVerify | -0.1 [-1.8, 1.7] | +0.8 [-1.0, 2.5] | -3.9 [-7.4, -0.4] | -7.0 [-10.2, -3.8] | -4.9 [-8.4, -1.7] |
| ExpertQA | -0.5 [-2.6, 1.9] | +0.1 [-2.0, 2.1] | -5.1 [-9.4, -1.1] | -4.4 [-7.6, -1.0] | -7.7 [-11.4, -3.7] |
| FactCheck-GPT | -3.1 [-5.2, -1.3] | +5.3 [3.2, 7.9] | -3.7 [-6.9, -0.5] | -5.3 [-8.5, -2.0] | -4.9 [-8.2, -1.7] |
| Lfqa | -2.5 [-3.8, -1.1] | +1.8 [0.5, 3.1] | -7.2 [-10.0, -4.4] | -8.4 [-10.9, -5.9] | -8.5 [-11.4, -5.8] |
| RAGTruth | -0.2 [-3.1, 3.0] | +2.0 [-0.9, 4.4] | -2.3 [-7.6, 3.4] | -8.3 [-13.9, -2.4] | -6.3 [-11.8, -0.3] |
| Reveal | +0.5 [-0.9, 1.6] | +2.4 [0.4, 4.7] | -1.6 [-4.3, 1.3] | -4.9 [-7.6, -2.1] | -2.1 [-5.0, 1.0] |
| TofuEval-MediaS | -1.7 [-4.1, 0.8] | +3.1 [1.2, 5.2] | -3.1 [-7.2, 1.6] | -7.1 [-10.9, -2.8] | -8.7 [-12.9, -3.8] |
| TofuEval-MeetB | -2.7 [-4.4, -0.8] | +4.1 [2.3, 5.9] | -4.9 [-9.1, -0.5] | -8.8 [-12.7, -4.6] | -10.1 [-14.4, -5.6] |
| Wice | -3.9 [-6.7, -1.4] | +1.8 [0.4, 3.8] | -17.5 [-22.9, -11.7] | -8.2 [-13.0, -3.3] | -13.1 [-18.7, -7.5] |

## Latency per claim, one claim at a time on CPU (seconds)

| System | mean | p50 | p95 | errors or timeouts |
| --- | ---: | ---: | ---: | ---: |
| Lumen verifier | 0.44 | 0.19 | 1.70 | 0 |
| Lumen M57 at margin 0.05 | 0.40 | 0.16 | 1.54 | 0 |
| Lumen 0.1.2, before | 0.35 | 0.22 | 1.32 | 0 |
| HHEM-2.1-Open | 1.97 | 0.73 | 6.78 | 54 |
| MiniCheck-RoBERTa-L | 3.18 | 2.50 | 9.51 | 0 |
| MiniCheck-Flan-T5-L | 5.87 | 2.76 | 18.29 | 9 |

A claim a checker failed on counts as a verdict of unsupported. The effect:

| Subset | System | errors | balanced accuracy | without the failed claims |
| --- | --- | ---: | ---: | ---: |
| ClaimVerify | HHEM-2.1-Open | 35 | 74.0 | 74.5 |
| ClaimVerify | MiniCheck-Flan-T5-L | 9 | 75.0 | 74.9 |
| ExpertQA | HHEM-2.1-Open | 7 | 58.7 | 58.8 |
| Wice | HHEM-2.1-Open | 12 | 76.8 | 76.7 |

## By document length

| Document length | n | Lumen verifier BAcc / p50 s | Lumen M57 at margin 0.05 BAcc / p50 s | Lumen 0.1.2, before BAcc / p50 s | HHEM-2.1-Open BAcc / p50 s | MiniCheck-RoBERTa-L BAcc / p50 s | MiniCheck-Flan-T5-L BAcc / p50 s |
| --- | ---: | --- | --- | --- | --- | --- | --- |
| under 1k chars | 2955 | 64.8 / 0.11 | 66.9 / 0.11 | 62.5 / 0.10 | 73.6 / 0.16 | 70.2 / 0.45 | 71.8 / 0.65 |
| 1k to 4k | 3434 | 66.5 / 0.26 | 68.8 / 0.24 | 63.8 / 0.33 | 75.9 / 0.78 | 78.2 / 3.00 | 76.6 / 2.93 |
| 4k to 16k | 2363 | 66.7 / 0.61 | 68.6 / 0.38 | 63.9 / 0.23 | 73.3 / 2.09 | 74.2 / 3.61 | 76.5 / 7.31 |
| over 16k | 220 | 63.5 / 1.85 | 65.1 / 1.18 | 63.2 / 0.31 | 67.5 / 24.12 | 74.6 / 24.71 | 70.7 / 47.71 |

## Lumen verdicts

| Subset | catches unsupported | keeps supported | multi-sentence claims |
| --- | ---: | ---: | ---: |
| AggreFact-CNN | 87.7 | 23.4 | 276 |
| AggreFact-XSum | 98.5 | 13.3 | 1 |
| ClaimVerify | 85.3 | 54.8 | 15 |
| ExpertQA | 87.4 | 20.0 | 14 |
| FactCheck-GPT | 93.9 | 41.7 | 60 |
| Lfqa | 96.3 | 55.6 | 10 |
| RAGTruth | 90.8 | 38.2 | 18 |
| Reveal | 90.9 | 78.3 | 17 |
| TofuEval-MediaS | 85.5 | 44.2 | 20 |
| TofuEval-MeetB | 85.3 | 49.0 | 0 |
| Wice | 98.0 | 20.7 | 11 |
