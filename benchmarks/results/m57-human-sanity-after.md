# m57-human-sanity-after

100 claims. The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, which could see the construction labels and checker outputs; originals and reasons kept per claim. Not a blind human adjudication.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.85 [0.75, 0.93] | 0.87 [0.77, 0.96] | 89 | 1297 | 1.00 | 1.00 | 0.95 | 0.90 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall legacy | 0.85 [0.75, 0.93] | 0.87 [0.77, 0.96] | 89 | 1297 | 1.00 | 1.00 | 0.95 | 0.90 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.70 [0.58, 0.80] | 0.74 [0.60, 0.87] | 89 | 1297 | 1.00 | 1.00 | 0.95 | 0.75 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.78 [0.68, 0.88] | 0.77 [0.65, 0.89] | 125 | 1883 | 1.00 | 1.00 | 0.85 | 0.85 | 0.53 | 0.90 |
| nli-deberta-v3-small legacy | 0.78 [0.68, 0.88] | 0.77 [0.65, 0.89] | 125 | 1883 | 1.00 | 1.00 | 0.85 | 0.85 | 0.53 | 0.90 |
| nli-deberta-v3-small unguarded | 0.65 [0.53, 0.77] | 0.65 [0.51, 0.78] | 125 | 1883 | 1.00 | 1.00 | 0.85 | 0.70 | 0.13 | 0.90 |
