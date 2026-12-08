# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@00dc2b47681ca42259b7f242db7f0436d84ef671 | lumen@923adf885082ecb23e650f7a68c25f69030dfa0a |
|---|---:|---:|---:|
| AggreFact-CNN | 459 | 59.0 | 59.0 (-0.0 to -0.0) |
| AggreFact-XSum | 777 | 60.9 | 60.9 (-0.0 to -0.0) |
| ClaimVerify | 1000 | 78.0 | 77.8 (-0.8 to -0.0) |
| ExpertQA | 1000 | 54.8 | 54.8 (-0.0 to -0.0) |
| FactCheck-GPT | 1000 | 67.6 | 67.5 (-0.2 to -0.0) |
| Lfqa | 1000 | 80.2 | 80.0 (-0.5 to -0.0) |
| RAGTruth | 1000 | 66.6 | 67.2 (-0.0 to +1.9) |
| Reveal | 1000 | 83.3 | 83.3 (-0.2 to +0.2) |
| TofuEval-MediaS | 1000 | 64.3 | 64.3 (-0.2 to -0.0) |
| TofuEval-MeetB | 1000 | 68.3 | 68.4 (-0.2 to +0.4) |
| Wice | 349 | 67.2 | 66.8 (-1.4 to -0.0) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@00dc2b47681ca42259b7f242db7f0436d84ef671 | 68.2 | 0.737 | 53.5 | 83.0 | 344 | 1445 |
| lumen@923adf885082ecb23e650f7a68c25f69030dfa0a | 68.2 | 0.737 | 53.4 | 83.0 | 328 | 1383 |

## Decision rules for lumen@00dc2b47681ca42259b7f242db7f0436d84ef671 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 68.2 | 68.0 | 67.9 |
| 0.35 | 68.2 | 68.0 | 67.9 |
| 0.25 | 68.2 | 68.0 | 67.9 |
| 0.15 | 68.2 | 68.0 | 67.9 |
| 0.1 | 68.2 | 68.0 | 67.9 |
| 0.05 | 68.2 | 68.0 | 67.9 |
| 0.0 | 68.4 | 68.2 | 68.1 |

## Decision rules for lumen@923adf885082ecb23e650f7a68c25f69030dfa0a (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 68.2 | 67.9 | 67.9 |
| 0.35 | 68.2 | 67.9 | 67.9 |
| 0.25 | 68.2 | 67.9 | 67.9 |
| 0.15 | 68.2 | 67.9 | 67.9 |
| 0.1 | 68.2 | 67.9 | 67.9 |
| 0.05 | 68.2 | 67.9 | 67.9 |
| 0.0 | 68.4 | 68.1 | 68.1 |
