# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | lumen@abl-m57-margin45 |
|---|---:|---:|
| AggreFact-CNN | 459 | 50.5 |
| AggreFact-XSum | 777 | 53.8 |
| ClaimVerify | 1000 | 72.1 |
| ExpertQA | 1000 | 51.6 |
| FactCheck-GPT | 1000 | 60.1 |
| Lfqa | 1000 | 71.6 |
| RAGTruth | 1000 | 61.9 |
| Reveal | 1000 | 78.8 |
| TofuEval-MediaS | 1000 | 57.2 |
| TofuEval-MeetB | 1000 | 60.4 |
| Wice | 349 | 58.1 |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| lumen@abl-m57-margin45 | 61.4 | 0.720 | 29.2 | 93.6 | 410 | 1563 |

## Decision rules for lumen@abl-m57-margin45 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 61.5 | 61.3 | 61.5 |
| 0.35 | 63.9 | 63.9 | 64.0 |
| 0.25 | 64.9 | 64.8 | 64.9 |
| 0.15 | 65.3 | 65.2 | 65.2 |
| 0.1 | 65.6 | 65.5 | 65.5 |
| 0.05 | 65.8 | 65.7 | 65.7 |
| 0.0 | 66.1 | 65.9 | 65.9 |
