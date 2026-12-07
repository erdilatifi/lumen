# m54-human-sanity-before

100 claims. The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, which could see the construction labels and checker outputs; originals and reasons kept per claim. Not a blind human adjudication.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.83 [0.73, 0.92] | 0.87 [0.77, 0.96] | 64 | 1016 | 1.00 | 1.00 | 0.95 | 0.85 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall legacy | 0.83 [0.73, 0.92] | 0.87 [0.77, 0.96] | 64 | 1016 | 1.00 | 1.00 | 0.95 | 0.85 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.68 [0.56, 0.79] | 0.74 [0.60, 0.87] | 64 | 1016 | 1.00 | 1.00 | 0.95 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.81 [0.71, 0.91] | 0.79 [0.67, 0.90] | 85 | 1176 | 1.00 | 1.00 | 0.85 | 0.85 | 0.60 | 1.00 |
| nli-deberta-v3-small legacy | 0.81 [0.71, 0.91] | 0.79 [0.67, 0.90] | 85 | 1176 | 1.00 | 1.00 | 0.85 | 0.85 | 0.60 | 1.00 |
| nli-deberta-v3-small unguarded | 0.65 [0.53, 0.76] | 0.63 [0.49, 0.76] | 85 | 1176 | 1.00 | 1.00 | 0.85 | 0.70 | 0.07 | 1.00 |
