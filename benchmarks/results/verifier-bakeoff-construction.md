# verifier-bakeoff-construction

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.35 [0.24, 0.47] | 0.29 [0.18, 0.41] | 0 | 1 | 1.00 | 1.00 | 0.60 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 191 | 707 | 1.00 | 1.00 | 1.00 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.66 [0.54, 0.78] | 0.64 [0.49, 0.78] | 209 | 813 | 0.90 | 1.00 | 0.90 | 0.70 | 0.20 | 1.00 |
