# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443 | lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443:high |
|---|---:|---:|---:|
| AggreFact-CNN | 558 | 55.5 | 56.5 (-3.0 to +3.8) |
| AggreFact-XSum | 558 | 55.9 | 57.3 (+0.3 to +2.5) |
| ClaimVerify | 1000 | 70.1 | 71.0 (-0.9 to +2.8) |
| ExpertQA | 1000 | 53.7 | 54.0 (-2.3 to +2.8) |
| FactCheck-GPT | 1000 | 67.8 | 70.7 (+0.8 to +4.8) |
| Lfqa | 1000 | 75.9 | 79.0 (+1.5 to +4.6) |
| RAGTruth | 1000 | 64.5 | 66.8 (-0.2 to +4.5) |
| Reveal | 1000 | 84.6 | 84.5 (-1.3 to +1.4) |
| TofuEval-MediaS | 726 | 64.8 | 66.5 (-0.6 to +3.9) |
| TofuEval-MeetB | 772 | 67.2 | 70.1 (+0.8 to +4.9) |
| Wice | 358 | 59.3 | 63.0 (+0.9 to +6.4) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443 | 65.4 | 0.739 | 39.9 | 90.9 | 321 | 1528 |
| lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443:high | 67.2 | 0.735 | 47.3 | 87.1 | 360 | 1708 |

## Decision rules for lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 65.4 | 65.4 | 65.5 |
| 0.35 | 65.4 | 65.4 | 65.4 |
| 0.25 | 66.1 | 66.1 | 66.1 |
| 0.15 | 66.8 | 66.9 | 66.8 |
| 0.1 | 67.0 | 67.0 | 67.0 |
| 0.05 | 67.1 | 67.2 | 67.0 |
| 0.0 | 67.4 | 67.5 | 67.1 |

## Decision rules for lumen@ab25b74c82547b0f5eae08d778eeab3cf1b2e443:high (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 67.2 | 67.2 | 67.0 |
| 0.35 | 67.2 | 67.2 | 67.0 |
| 0.25 | 67.5 | 67.5 | 67.3 |
| 0.15 | 67.6 | 67.6 | 67.4 |
| 0.1 | 67.7 | 67.7 | 67.5 |
| 0.05 | 67.6 | 67.6 | 67.4 |
| 0.0 | 67.7 | 67.7 | 67.5 |
