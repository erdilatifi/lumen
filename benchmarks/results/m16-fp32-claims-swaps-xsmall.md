# m16-fp32-claims-swaps-xsmall

106 claims. Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | number-near | number-far | name-near | name-far |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.17 [0.13, 0.22] | 0.61 [0.47, 0.75] | 0 | 1 | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| lexical unguarded | 0.00 [0.00, 0.01] | 0.01 [0.00, 0.03] | 0 | 1 | 1.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| nli-deberta-v3-xsmall | 0.58 [0.45, 0.71] | 0.87 [0.75, 0.96] | 75 | 270 | 0.97 | 0.81 | 0.85 | 0.45 | 0.70 |
| nli-deberta-v3-xsmall unguarded | 0.57 [0.44, 0.70] | 0.77 [0.63, 0.89] | 75 | 270 | 0.97 | 0.81 | 0.85 | 0.45 | 0.70 |
| nli-deberta-v3-small | 0.52 [0.40, 0.65] | 0.82 [0.70, 0.93] | 102 | 362 | 0.97 | 0.75 | 0.85 | 0.40 | 0.55 |
| nli-deberta-v3-small unguarded | 0.50 [0.37, 0.64] | 0.66 [0.51, 0.80] | 102 | 362 | 0.97 | 0.75 | 0.85 | 0.40 | 0.55 |
| nli-deberta-v3-xsmall-fp32 | 0.60 [0.47, 0.72] | 0.87 [0.75, 0.96] | 90 | 308 | 0.97 | 0.81 | 0.85 | 0.50 | 0.70 |
| nli-deberta-v3-xsmall-fp32 unguarded | 0.59 [0.46, 0.72] | 0.80 [0.67, 0.91] | 90 | 308 | 0.97 | 0.81 | 0.85 | 0.50 | 0.70 |
| nli-deberta-v3-small-fp32 | 0.60 [0.48, 0.72] | 0.91 [0.81, 0.98] | 130 | 464 | 0.97 | 0.81 | 0.80 | 0.55 | 0.70 |
| nli-deberta-v3-small-fp32 unguarded | 0.59 [0.46, 0.72] | 0.80 [0.67, 0.92] | 130 | 464 | 0.97 | 0.81 | 0.80 | 0.55 | 0.70 |

Supported-vs-not decisions that differ from `nli-deberta-v3-xsmall-fp32` on the same claims; bootstrap 95%.

| Verifier | Decisions flipped | Claims | Median speed-up |
| --- | --- | --- | --- |
| lexical | 0.151 [0.085, 0.226] | 106 | 231.37x |
| nli-deberta-v3-xsmall | 0.000 [0.000, 0.000] | 106 | 1.20x |
| nli-deberta-v3-small | 0.019 [0.000, 0.047] | 106 | 0.89x |
| nli-deberta-v3-small-fp32 | 0.019 [0.000, 0.047] | 106 | 0.69x |
