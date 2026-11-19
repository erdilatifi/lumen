# m16-fp32-claims-construction-xsmall

100 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.38 [0.27, 0.50] | 0.32 [0.21, 0.44] | 0 | 1 | 1.00 | 1.00 | 0.70 | 0.00 | 0.00 | 1.00 |
| lexical unguarded | 0.35 [0.24, 0.47] | 0.29 [0.18, 0.41] | 0 | 1 | 1.00 | 1.00 | 0.60 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 141 | 813 | 1.00 | 1.00 | 1.00 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.70 [0.58, 0.81] | 0.74 [0.60, 0.87] | 141 | 813 | 1.00 | 1.00 | 1.00 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.70 [0.58, 0.81] | 0.68 [0.53, 0.81] | 139 | 689 | 0.95 | 1.00 | 0.95 | 0.70 | 0.20 | 1.00 |
| nli-deberta-v3-small unguarded | 0.68 [0.56, 0.79] | 0.66 [0.52, 0.80] | 139 | 689 | 0.95 | 1.00 | 0.90 | 0.70 | 0.20 | 1.00 |
| nli-deberta-v3-xsmall-fp32 | 0.71 [0.59, 0.82] | 0.74 [0.60, 0.86] | 137 | 629 | 1.00 | 1.00 | 1.00 | 0.70 | 0.13 | 1.00 |
| nli-deberta-v3-xsmall-fp32 unguarded | 0.71 [0.59, 0.82] | 0.74 [0.60, 0.86] | 137 | 629 | 1.00 | 1.00 | 1.00 | 0.70 | 0.13 | 1.00 |
| nli-deberta-v3-small-fp32 | 0.74 [0.62, 0.85] | 0.75 [0.62, 0.87] | 181 | 794 | 0.95 | 1.00 | 0.95 | 0.80 | 0.27 | 1.00 |
| nli-deberta-v3-small-fp32 unguarded | 0.74 [0.62, 0.85] | 0.73 [0.59, 0.86] | 181 | 794 | 0.95 | 1.00 | 0.95 | 0.80 | 0.27 | 1.00 |

Supported-vs-not decisions that differ from `nli-deberta-v3-xsmall-fp32` on the same claims; bootstrap 95%.

| Verifier | Decisions flipped | Claims | Median speed-up |
| --- | --- | --- | --- |
| lexical | 0.300 [0.210, 0.390] | 100 | 418.11x |
| nli-deberta-v3-xsmall | 0.020 [0.000, 0.050] | 100 | 0.97x |
| nli-deberta-v3-small | 0.130 [0.070, 0.200] | 100 | 0.99x |
| nli-deberta-v3-small-fp32 | 0.070 [0.030, 0.120] | 100 | 0.76x |
