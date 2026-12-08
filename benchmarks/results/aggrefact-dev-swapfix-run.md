# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@47760a509a5a550230c445d2aa533b4d5d746234 | lumen@abl-chunks-ungated | lumen@main |
|---|---:|---:|---:|---:|
| AggreFact-CNN | 459 | 53.0 (-0.6 to +0.4) | 53.1 | 51.4 (-5.5 to +2.4) |
| AggreFact-XSum | 777 | 56.9 (-0.0 to -0.0) | 56.9 | 53.7 (-5.0 to -1.6) |
| ClaimVerify | 1000 | 77.4 (-1.1 to +0.1) | 77.9 | 71.9 (-8.1 to -4.1) |
| ExpertQA | 1000 | 54.4 (-0.3 to -0.0) | 54.6 | 51.5 (-5.5 to -0.5) |
| FactCheck-GPT | 1000 | 67.0 (-1.9 to +0.2) | 67.7 | 59.2 (-11.8 to -5.3) |
| Lfqa | 1000 | 78.4 (-0.3 to +0.3) | 78.4 | 71.4 (-8.8 to -5.1) |
| RAGTruth | 1000 | 65.7 (-0.9 to -0.3) | 66.3 | 61.4 (-7.9 to -1.8) |
| Reveal | 1000 | 83.3 (-1.7 to +0.2) | 84.1 | 78.3 (-8.6 to -3.1) |
| TofuEval-MediaS | 1000 | 60.8 (-0.8 to +0.4) | 60.9 | 57.2 (-6.1 to -1.0) |
| TofuEval-MeetB | 1000 | 63.9 (-1.2 to +0.1) | 64.3 | 59.8 (-7.5 to -1.9) |
| Wice | 349 | 62.4 (-1.4 to -0.0) | 62.9 | 57.4 (-9.0 to -2.2) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@47760a509a5a550230c445d2aa533b4d5d746234 | 65.7 | 0.720 | 44.7 | 86.8 | 263 | 1402 |
| lumen@abl-chunks-ungated | 66.1 | 0.726 | 45.4 | 86.8 | 354 | 1513 |
| lumen@main | 61.2 | 0.716 | 28.5 | 93.9 | 124 | 397 |

## Decision rules for lumen@47760a509a5a550230c445d2aa533b4d5d746234 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 65.7 | 65.7 | 65.7 |
| 0.35 | 65.7 | 65.7 | 65.7 |
| 0.25 | 65.7 | 65.7 | 65.7 |
| 0.15 | 65.7 | 65.7 | 65.7 |
| 0.1 | 65.7 | 65.7 | 65.7 |
| 0.05 | 65.7 | 65.7 | 65.7 |
| 0.0 | 66.0 | 65.9 | 65.9 |

## Decision rules for lumen@abl-chunks-ungated (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 66.1 | 66.0 | 66.0 |
| 0.35 | 66.1 | 66.0 | 66.0 |
| 0.25 | 66.1 | 66.0 | 66.0 |
| 0.15 | 66.1 | 66.0 | 66.0 |
| 0.1 | 66.1 | 66.0 | 66.0 |
| 0.05 | 66.1 | 66.0 | 66.0 |
| 0.0 | 66.4 | 66.2 | 66.1 |

## Decision rules for lumen@main (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 61.2 | 61.2 | 61.3 |
| 0.35 | 63.4 | 63.5 | 63.5 |
| 0.25 | 64.1 | 64.2 | 64.2 |
| 0.15 | 64.7 | 64.7 | 64.7 |
| 0.1 | 65.0 | 65.1 | 65.0 |
| 0.05 | 65.2 | 65.2 | 65.1 |
| 0.0 | 65.5 | 65.4 | 65.4 |
