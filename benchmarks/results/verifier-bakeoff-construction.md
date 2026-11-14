# verifier-bakeoff-construction

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.35 [0.24, 0.47] | 0.29 [0.18, 0.41] | 1 | 1 | 1.00 | 1.00 | 0.60 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.73 [0.61, 0.83] | 0.72 [0.58, 0.84] | 316 | 1272 | 1.00 | 1.00 | 1.00 | 0.70 | 0.20 | 1.00 |
| nli-deberta-v3-small | 0.66 [0.54, 0.78] | 0.62 [0.46, 0.76] | 405 | 1590 | 0.90 | 1.00 | 0.90 | 0.70 | 0.20 | 1.00 |
