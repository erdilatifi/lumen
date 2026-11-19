# verifier-bakeoff-human

100 claims. Labels written by hand.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.19 [0.10, 0.29] | 0.26 [0.14, 0.38] | 0 | 2 | 0.85 | 0.93 | 0.15 | 0.00 | 0.20 | 0.90 |
| lexical unguarded | 0.18 [0.09, 0.28] | 0.22 [0.11, 0.33] | 0 | 2 | 0.85 | 0.93 | 0.15 | 0.00 | 0.20 | 0.90 |
| nli-deberta-v3-xsmall | 0.42 [0.30, 0.53] | 0.70 [0.55, 0.82] | 109 | 1868 | 0.85 | 0.93 | 0.15 | 0.70 | 0.27 | 0.90 |
| nli-deberta-v3-xsmall unguarded | 0.42 [0.30, 0.53] | 0.70 [0.55, 0.82] | 109 | 1868 | 0.85 | 0.93 | 0.15 | 0.70 | 0.27 | 0.90 |
| nli-deberta-v3-small | 0.40 [0.29, 0.52] | 0.61 [0.46, 0.74] | 141 | 1995 | 0.85 | 0.93 | 0.15 | 0.70 | 0.27 | 0.90 |
| nli-deberta-v3-small unguarded | 0.40 [0.29, 0.52] | 0.59 [0.44, 0.72] | 141 | 1995 | 0.85 | 0.93 | 0.15 | 0.70 | 0.27 | 0.90 |
