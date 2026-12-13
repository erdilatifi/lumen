# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@47760a509a5a550230c445d2aa533b4d5d746234 | lumen@5f1661021b91fa85ddb4b8ba1a8d7e025d6e354c |
|---|---:|---:|---:|
| AggreFact-CNN | 459 | 52.9 | 58.9 (+3.6 to +8.2) |
| AggreFact-XSum | 777 | 56.9 | 60.9 (+2.3 to +5.7) |
| ClaimVerify | 1000 | 77.5 | 77.9 (-1.5 to +1.9) |
| ExpertQA | 1000 | 54.6 | 54.9 (-1.1 to +1.5) |
| FactCheck-GPT | 1000 | 66.9 | 67.6 (-0.0 to +1.6) |
| Lfqa | 1000 | 78.4 | 80.1 (+0.6 to +2.8) |
| RAGTruth | 1000 | 65.7 | 67.2 (-0.5 to +3.1) |
| Reveal | 1000 | 83.3 | 83.2 (-0.3 to -0.0) |
| TofuEval-MediaS | 1000 | 60.9 | 64.2 (+0.9 to +5.7) |
| TofuEval-MeetB | 1000 | 64.1 | 68.3 (+1.4 to +6.5) |
| Wice | 349 | 62.4 | 66.8 (+1.5 to +7.5) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@47760a509a5a550230c445d2aa533b4d5d746234 | 65.8 | 0.720 | 44.7 | 86.9 | 340 | 1527 |
| lumen@5f1661021b91fa85ddb4b8ba1a8d7e025d6e354c | 68.2 | 0.737 | 53.3 | 83.1 | 309 | 1398 |

## Decision rules for lumen@47760a509a5a550230c445d2aa533b4d5d746234 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 65.8 | 65.7 | 65.7 |
| 0.35 | 65.8 | 65.7 | 65.7 |
| 0.25 | 65.8 | 65.7 | 65.7 |
| 0.15 | 65.8 | 65.7 | 65.7 |
| 0.1 | 65.8 | 65.7 | 65.7 |
| 0.05 | 65.8 | 65.7 | 65.7 |
| 0.0 | 66.0 | 65.9 | 65.9 |

## Decision rules for lumen@5f1661021b91fa85ddb4b8ba1a8d7e025d6e354c (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 68.2 | 68.0 | 67.9 |
| 0.35 | 68.2 | 68.0 | 67.9 |
| 0.25 | 68.2 | 68.0 | 67.9 |
| 0.15 | 68.2 | 68.0 | 67.9 |
| 0.1 | 68.2 | 68.0 | 67.9 |
| 0.05 | 68.2 | 68.0 | 67.9 |
| 0.0 | 68.4 | 68.2 | 68.1 |
