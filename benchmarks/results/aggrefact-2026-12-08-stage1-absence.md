# Grounding stage 1: evidence of absence on LLM-AggreFact dev

System `probe@47760a509a5a550230c445d2aa533b4d5d746234`, run 47964443501, harness commit 3ebc405a10c0f28895c0b5cf17f3f3bbaf0031a8. 9585 claims. dev-A is 60% of each subset (seed 0), dev-B the rest. The test split was not read.

## Verdict

Go: novel_number, novel_name, novel_mass passed the admission rule and go to the stage 5 combiner. The unsupported-side rule does not ship: on dev-B it decides 14.6% of claims at 75.3% accuracy, lower bound 72.1% against a 95% requirement.

## Admission (information added to the score, pooled)

| signal | AUROC | I(Y;S) bits | added bits | 95% CI | admitted |
| --- | ---: | ---: | ---: | --- | --- |
| novel_number | 0.439 | 0.0369 | 0.0187 | 0.0133 to 0.0243 | yes |
| novel_name | 0.458 | 0.0182 | 0.0107 | 0.0055 to 0.0172 | yes |
| novel_mass | 0.286 | 0.1083 | 0.0446 | 0.0356 to 0.0556 | yes |

Subsets of 11 that pass the same gate alone: novel_number 5, novel_name 2, novel_mass 11.

AUROC ranks support, so a novelty signal that marks unsupported claims is below 0.5.

## Likelihood ratios, pooled

| signal | from | to | claims | LR(unsupported) |
| --- | ---: | ---: | ---: | ---: |
| novel_number | 0.000 | 0.000 | 8822 | 0.88 |
| novel_number | 1.000 | 1.000 | 763 | 5.73 |
| novel_name | 0.000 | 0.000 | 8905 | 0.91 |
| novel_name | 1.000 | 1.000 | 680 | 3.26 |
| novel_mass | 0.000 | 0.000 | 1761 | 0.27 |
| novel_mass | 0.011 | 0.045 | 156 | 0.91 |
| novel_mass | 0.045 | 0.122 | 959 | 0.63 |
| novel_mass | 0.122 | 0.197 | 958 | 0.57 |
| novel_mass | 0.197 | 0.276 | 959 | 0.74 |
| novel_mass | 0.276 | 0.370 | 958 | 1.22 |
| novel_mass | 0.370 | 0.469 | 958 | 1.54 |
| novel_mass | 0.469 | 0.573 | 959 | 2.02 |
| novel_mass | 0.573 | 0.708 | 958 | 2.64 |
| novel_mass | 0.708 | 1.000 | 959 | 3.94 |

## Unsupported side

Decide unsupported when the flag is set. The lower bound is one-sided Clopper-Pearson, delta 0.05.

| flag | part | claims | decided | coverage % | accuracy % | lower bound % |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| novel_number or novel_name | dev-A | 5750 | 772 | 13.4 | 78.9 | 76.3 |
| novel_number or novel_name | dev-B | 3835 | 559 | 14.6 | 75.3 | 72.1 |
| novel_number or novel_name | dev | 9585 | 1331 | 13.9 | 77.4 | 75.4 |
| novel_number | dev-A | 5750 | 449 | 7.8 | 83.3 | 80.1 |
| novel_number | dev-B | 3835 | 314 | 8.2 | 78.3 | 74.2 |
| novel_number | dev | 9585 | 763 | 8.0 | 81.3 | 78.8 |
| novel_name | dev-A | 5750 | 391 | 6.8 | 76.5 | 72.7 |
| novel_name | dev-B | 3835 | 289 | 7.5 | 74.0 | 69.5 |
| novel_name | dev | 9585 | 680 | 7.1 | 75.4 | 72.6 |

`novel_number or novel_name` by subset, all of dev:

| subset | claims | decided | coverage % | accuracy % | lower bound % |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 31 | 6.8 | 45.2 | 29.7 |
| AggreFact-XSum | 777 | 211 | 27.2 | 73.5 | 68.0 |
| ClaimVerify | 1000 | 57 | 5.7 | 61.4 | 49.7 |
| ExpertQA | 1000 | 114 | 11.4 | 27.2 | 20.4 |
| FactCheck-GPT | 1000 | 266 | 26.6 | 91.0 | 87.5 |
| Lfqa | 1000 | 79 | 7.9 | 73.4 | 64.0 |
| RAGTruth | 1000 | 34 | 3.4 | 47.1 | 32.2 |
| Reveal | 1000 | 337 | 33.7 | 95.8 | 93.6 |
| TofuEval-MediaS | 1000 | 40 | 4.0 | 42.5 | 29.2 |
| TofuEval-MeetB | 1000 | 49 | 4.9 | 63.3 | 50.5 |
| Wice | 349 | 113 | 32.4 | 95.6 | 90.9 |

## Supported if score >= t_low and novel_mass <= m

Cut-offs are fitted on dev-A for the highest mean balanced accuracy over subsets. `score only` fits t_low alone, to separate what the mass adds.

- score and mass: t_low = 0.1254, m = 0.8210
- score only: t_low = 0.1254, m = 1.0000

| rule | part | BAcc | supported kept % | unsupported caught % |
| --- | --- | ---: | ---: | ---: |
| M57 verdicts | dev-A | 66.7 | 45.7 | 90.1 |
| M57 verdicts | dev-B | 64.1 | 45.7 | 88.6 |
| M57 verdicts | dev | 65.7 | 45.7 | 89.5 |
| score and mass | dev-A | 68.9 | 61.9 | 79.1 |
| score and mass | dev-B | 65.1 | 61.2 | 76.4 |
| score and mass | dev | 67.4 | 61.6 | 78.0 |
| score only | dev-A | 68.8 | 62.4 | 78.4 |
| score only | dev-B | 65.1 | 61.6 | 75.9 |
| score only | dev | 67.3 | 62.1 | 77.4 |

- dev-B, score and mass minus M57 verdicts: 95% bootstrap interval -0.5 to +2.7 points
- dev-B, score and mass minus score only: 95% bootstrap interval -0.3 to +0.3 points
