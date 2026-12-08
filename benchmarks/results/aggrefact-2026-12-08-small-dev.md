# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@8e893b2e3528fd5a8872b52b26917d3ec39b27ed | lumen@abl-small-m57 |
|---|---:|---:|---:|
| AggreFact-CNN | 459 | 53.1 | 54.9 (-4.0 to +7.3) |
| AggreFact-XSum | 777 | 56.9 | 54.6 (-4.3 to -0.3) |
| ClaimVerify | 1000 | 77.5 | 74.4 (-5.3 to -1.0) |
| ExpertQA | 1000 | 54.4 | 53.5 (-3.5 to +1.7) |
| FactCheck-GPT | 1000 | 67.0 | 65.1 (-5.5 to +1.8) |
| Lfqa | 1000 | 78.2 | 76.0 (-4.5 to -0.0) |
| RAGTruth | 1000 | 65.7 | 63.6 (-5.6 to +1.1) |
| Reveal | 1000 | 83.3 | 81.6 (-4.1 to +0.8) |
| TofuEval-MediaS | 1000 | 60.9 | 60.6 (-2.8 to +2.3) |
| TofuEval-MeetB | 1000 | 63.9 | 65.1 (-1.7 to +3.7) |
| Wice | 349 | 62.4 | 60.9 (-5.4 to +1.9) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@8e893b2e3528fd5a8872b52b26917d3ec39b27ed | 65.8 | 0.720 | 44.7 | 86.8 | 301 | 1386 |
| lumen@abl-small-m57 | 64.6 | 0.720 | 41.6 | 87.5 | 421 | 1862 |

## Decision rules for lumen@8e893b2e3528fd5a8872b52b26917d3ec39b27ed (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 65.8 | 65.7 | 65.7 |
| 0.35 | 65.8 | 65.7 | 65.7 |
| 0.25 | 65.8 | 65.7 | 65.7 |
| 0.15 | 65.8 | 65.7 | 65.7 |
| 0.1 | 65.8 | 65.7 | 65.7 |
| 0.05 | 65.8 | 65.7 | 65.7 |
| 0.0 | 66.0 | 65.9 | 65.9 |

## Decision rules for lumen@abl-small-m57 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 64.6 | 64.4 | 64.3 |
| 0.35 | 66.8 | 66.5 | 66.4 |
| 0.25 | 67.0 | 66.7 | 66.6 |
| 0.15 | 67.1 | 66.7 | 66.6 |
| 0.1 | 67.0 | 66.8 | 66.6 |
| 0.05 | 67.1 | 66.8 | 66.7 |
| 0.0 | 67.4 | 67.1 | 66.9 |
