# verifier-bakeoff-human-adjudicated

100 claims. The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, which could see the construction labels and checker outputs; originals and reasons kept per claim. Not a blind human adjudication.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.36 [0.25, 0.48] | 0.29 [0.18, 0.42] | 0 | 2 | 1.00 | 1.00 | 0.65 | 0.00 | 0.00 | 1.00 |
| lexical unguarded | 0.31 [0.21, 0.44] | 0.25 [0.15, 0.37] | 0 | 2 | 1.00 | 1.00 | 0.50 | 0.00 | 0.00 | 1.00 |
| nli-deberta-v3-xsmall | 0.68 [0.56, 0.79] | 0.74 [0.60, 0.87] | 109 | 1868 | 1.00 | 1.00 | 0.95 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.68 [0.56, 0.79] | 0.74 [0.60, 0.87] | 109 | 1868 | 1.00 | 1.00 | 0.95 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.65 [0.53, 0.76] | 0.65 [0.51, 0.78] | 141 | 1995 | 1.00 | 1.00 | 0.85 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small unguarded | 0.65 [0.53, 0.76] | 0.63 [0.49, 0.76] | 141 | 1995 | 1.00 | 1.00 | 0.85 | 0.70 | 0.07 | 1.00 |
