# LLM-AggreFact head-to-head

Label type: measured against the benchmark's human labels. Runs 47796055456, 47850252289 on GitHub-hosted runners such as Linux-7.0.0-1020-azure-x86_64-with-glibc2.43, AMD EPYC 7763 64-Core Processor, 4 logical CPUs, 15983 MB RAM, runner image 20261129.15.1. Test split, seed 0, at most 1000 claims per subset drawn at random; every system scores the same claims.

## Balanced accuracy per subset (percent, 95% bootstrap interval)

| Subset | n | Lumen verifier | HHEM-2.1-Open | MiniCheck-RoBERTa-L | MiniCheck-Flan-T5-L |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 558 of 558 | 54.9 [50.9, 58.4] | 62.9 [56.7, 68.7] | 63.7 [57.2, 70.6] | 69.9 [63.1, 76.5] |
| AggreFact-XSum | 558 of 558 | 54.2 [52.5, 56.1] | 70.6 [67.0, 74.1] | 70.8 [66.9, 74.8] | 74.3 [70.6, 78.0] |
| ClaimVerify | 1000 of 1088 | 69.2 [66.8, 71.6] | 74.0 [70.8, 77.1] | 77.1 [73.9, 80.0] | 75.0 [71.8, 78.0] |
| ExpertQA | 1000 of 3702 | 53.5 [51.4, 55.6] | 58.7 [54.8, 63.1] | 58.0 [54.4, 61.4] | 61.3 [57.7, 65.3] |
| FactCheck-GPT | 1000 of 1566 | 62.5 [59.6, 65.8] | 71.5 [68.1, 74.9] | 73.1 [69.9, 76.4] | 72.7 [69.4, 76.1] |
| Lfqa | 1000 of 1911 | 74.2 [72.0, 76.3] | 83.1 [80.7, 85.5] | 84.4 [82.0, 86.5] | 84.4 [82.4, 86.8] |
| RAGTruth | 1000 of 16371 | 62.5 [59.6, 65.0] | 66.8 [61.3, 73.0] | 72.8 [67.5, 78.0] | 70.8 [65.4, 75.8] |
| Reveal | 1000 of 1710 | 82.2 [79.2, 85.3] | 86.2 [84.2, 88.1] | 89.4 [87.7, 91.3] | 86.7 [84.5, 88.8] |
| TofuEval-MediaS | 726 of 726 | 61.7 [58.8, 64.8] | 67.9 [64.1, 71.8] | 71.9 [67.8, 75.9] | 73.6 [69.5, 77.5] |
| TofuEval-MeetB | 772 of 772 | 63.1 [59.7, 66.2] | 72.1 [67.9, 76.2] | 75.9 [72.0, 80.1] | 77.3 [73.3, 81.2] |
| Wice | 358 of 358 | 57.5 [54.1, 61.4] | 76.8 [71.5, 81.6] | 67.6 [62.5, 72.8] | 72.4 [67.2, 77.6] |
| **Average of subsets** | | 63.2 | 71.9 | 73.2 | 74.4 |

## Lumen minus each other system, per subset (points of balanced accuracy, paired 95% interval)

| Subset | HHEM-2.1-Open | MiniCheck-RoBERTa-L | MiniCheck-Flan-T5-L |
| --- | ---: | ---: | ---: |
| AggreFact-CNN | -8.0 [-14.4, -1.8] | -8.9 [-15.6, -2.1] | -15.1 [-21.7, -7.9] |
| AggreFact-XSum | -16.4 [-20.2, -12.4] | -16.6 [-20.6, -12.6] | -20.1 [-23.8, -16.2] |
| ClaimVerify | -4.7 [-8.3, -1.2] | -7.9 [-11.0, -4.6] | -5.8 [-9.1, -2.4] |
| ExpertQA | -5.2 [-9.4, -1.3] | -4.5 [-7.9, -1.1] | -7.8 [-11.7, -3.7] |
| FactCheck-GPT | -9.0 [-12.4, -5.9] | -10.6 [-13.9, -7.4] | -10.2 [-13.6, -6.8] |
| Lfqa | -9.0 [-11.9, -6.1] | -10.2 [-12.6, -7.4] | -10.3 [-13.3, -7.5] |
| RAGTruth | -4.2 [-10.1, 1.5] | -10.3 [-15.2, -4.8] | -8.3 [-13.3, -2.8] |
| Reveal | -4.0 [-7.3, -0.7] | -7.2 [-10.5, -4.2] | -4.5 [-7.9, -1.2] |
| TofuEval-MediaS | -6.2 [-10.4, -1.9] | -10.2 [-14.4, -6.3] | -11.9 [-16.3, -7.3] |
| TofuEval-MeetB | -9.0 [-13.2, -4.7] | -12.9 [-16.9, -8.9] | -14.3 [-18.5, -9.9] |
| Wice | -19.3 [-24.6, -13.6] | -10.0 [-15.2, -5.0] | -14.9 [-20.4, -9.5] |

## Latency per claim, one claim at a time on CPU (seconds)

| System | mean | p50 | p95 | errors or timeouts |
| --- | ---: | ---: | ---: | ---: |
| Lumen verifier | 0.35 | 0.22 | 1.32 | 0 |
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

| Document length | n | Lumen verifier BAcc / p50 s | HHEM-2.1-Open BAcc / p50 s | MiniCheck-RoBERTa-L BAcc / p50 s | MiniCheck-Flan-T5-L BAcc / p50 s |
| --- | ---: | --- | --- | --- | --- |
| under 1k chars | 2955 | 62.5 / 0.10 | 73.6 / 0.16 | 70.2 / 0.45 | 71.8 / 0.65 |
| 1k to 4k | 3434 | 63.8 / 0.33 | 75.9 / 0.78 | 78.2 / 3.00 | 76.6 / 2.93 |
| 4k to 16k | 2363 | 63.9 / 0.23 | 73.3 / 2.09 | 74.2 / 3.61 | 76.5 / 7.31 |
| over 16k | 220 | 63.2 / 0.31 | 67.5 / 24.12 | 74.6 / 24.71 | 70.7 / 47.71 |

## Lumen verdicts

| Subset | catches unsupported | keeps supported | multi-sentence claims |
| --- | ---: | ---: | ---: |
| AggreFact-CNN | 93.0 | 16.8 | 276 |
| AggreFact-XSum | 99.3 | 9.1 | 1 |
| ClaimVerify | 92.3 | 46.2 | 15 |
| ExpertQA | 94.3 | 12.8 | 14 |
| FactCheck-GPT | 97.1 | 27.9 | 60 |
| Lfqa | 98.8 | 49.5 | 10 |
| RAGTruth | 96.1 | 29.0 | 18 |
| Reveal | 95.7 | 68.7 | 17 |
| TofuEval-MediaS | 89.0 | 34.5 | 20 |
| TofuEval-MeetB | 88.0 | 38.1 | 0 |
| Wice | 98.0 | 17.1 | 11 |
