# LLM-AggreFact ablation

## Balanced accuracy by subset

| Subset | n | probe@claude/ship-combiner-2side-a02429 | probe@claude/ship-combiner-2side-a02429+lumen-ground-small | probe@claude/ship-combiner-2side-a02429+lumen-ground-xsmall |
|---|---:|---:|---:|---:|
| AggreFact-CNN | 459 | 58.8 | 58.8 (-6.4 to +5.6) | 62.4 (-1.2 to +8.2) |
| AggreFact-XSum | 777 | 58.8 | 60.6 (-0.5 to +4.2) | 60.2 (-0.4 to +3.0) |
| ClaimVerify | 1000 | 77.4 | 76.2 (-4.2 to +1.5) | 75.7 (-4.1 to +0.8) |
| ExpertQA | 1000 | 53.4 | 55.0 (-1.2 to +4.2) | 54.4 (-1.6 to +3.4) |
| FactCheck-GPT | 1000 | 63.8 | 70.8 (+3.6 to +10.5) | 71.5 (+4.8 to +11.3) |
| Lfqa | 1000 | 77.9 | 80.2 (-0.2 to +4.7) | 80.1 (+0.4 to +3.9) |
| RAGTruth | 1000 | 65.3 | 69.4 (+1.2 to +7.0) | 66.5 (-1.7 to +3.7) |
| Reveal | 1000 | 81.9 | 85.1 (+0.8 to +5.6) | 83.7 (-0.1 to +3.7) |
| TofuEval-MediaS | 1000 | 64.3 | 63.1 (-4.4 to +2.1) | 63.5 (-3.6 to +1.7) |
| TofuEval-MeetB | 1000 | 68.8 | 70.3 (-2.0 to +4.7) | 68.9 (-2.4 to +2.6) |
| Wice | 349 | 65.3 | 65.7 (-4.2 to +4.8) | 66.4 (-2.6 to +4.7) |

## Averages over subsets

| System | BAcc | AUROC | Supported kept | Unsupported caught | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| probe@claude/ship-combiner-2side-a02429 | 66.9 | 0.738 | 46.3 | 87.4 | 524 | 2540 |
| probe@claude/ship-combiner-2side-a02429+lumen-ground-small | 68.7 | 0.739 | 59.0 | 78.3 | 674 | 3479 |
| probe@claude/ship-combiner-2side-a02429+lumen-ground-xsmall | 68.5 | 0.746 | 56.1 | 80.8 | 587 | 2932 |

## Decision rules for probe@claude/ship-combiner-2side-a02429 (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 66.9 | 66.8 | 66.7 |
| 0.35 | 66.9 | 66.8 | 66.7 |
| 0.25 | 67.6 | 67.5 | 67.3 |
| 0.15 | 68.0 | 67.9 | 67.7 |
| 0.1 | 68.2 | 68.1 | 68.0 |
| 0.05 | 68.3 | 68.1 | 68.1 |
| 0.0 | 68.4 | 68.2 | 68.1 |

## Decision rules for probe@claude/ship-combiner-2side-a02429+lumen-ground-small (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 68.7 | 68.6 | 68.1 |
| 0.35 | 68.7 | 68.6 | 68.1 |
| 0.25 | 68.7 | 68.6 | 68.1 |
| 0.15 | 68.7 | 68.6 | 68.1 |
| 0.1 | 68.7 | 68.6 | 68.1 |
| 0.05 | 68.7 | 68.6 | 68.1 |
| 0.0 | 68.7 | 68.6 | 68.1 |

## Decision rules for probe@claude/ship-combiner-2side-a02429+lumen-ground-xsmall (average balanced accuracy)

| Margin | all sentences | 75% | 50% |
|---:|---:|---:|---:|
| 0.45 | 68.5 | 68.2 | 68.1 |
| 0.35 | 68.5 | 68.2 | 68.1 |
| 0.25 | 68.5 | 68.2 | 68.1 |
| 0.15 | 68.5 | 68.2 | 68.1 |
| 0.1 | 68.5 | 68.2 | 68.1 |
| 0.05 | 68.5 | 68.2 | 68.1 |
| 0.0 | 68.5 | 68.2 | 68.1 |
