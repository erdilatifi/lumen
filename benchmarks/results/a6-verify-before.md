# a6-verify-before

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

Baseline for the clause re-check experiment: clauses re-checked against all 3 premises (the shipped behaviour).

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 191 | 784 | 1.00 | 1.00 | 1.00 | 0.70 | 0.07 | 1.00 |
