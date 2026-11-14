# a6-verify-after

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

Variant: clauses re-checked against the top 2 premises only. Not kept; see ADR 0012.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.61 [0.48, 0.74] | 0.74 [0.60, 0.87] | 112 | 371 | 1.00 | 1.00 | 0.70 | 0.75 | 0.07 | 1.00 |
