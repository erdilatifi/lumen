# verifier-bakeoff-construction

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.28 [0.17, 0.40] | 0.29 [0.18, 0.41] | 1 | 4 | 1.00 | 1.00 | 0.40 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.41 [0.27, 0.54] | 0.77 [0.64, 0.89] | 1542 | 2480 | 1.00 | 1.00 | 0.00 | 0.85 | 0.13 | 1.00 |
| nli-deberta-v3-small | 0.39 [0.25, 0.54] | 0.69 [0.54, 0.83] | 1377 | 2188 | 0.90 | 1.00 | 0.10 | 0.70 | 0.27 | 1.00 |
