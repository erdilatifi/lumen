# m57-human-sanity-before

100 claims. The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, which could see the construction labels and checker outputs; originals and reasons kept per claim. Not a blind human adjudication.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.85 [0.75, 0.93] | 0.87 [0.77, 0.96] | 88 | 934 | 1.00 | 1.00 | 0.95 | 0.90 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall legacy | 0.85 [0.75, 0.93] | 0.87 [0.77, 0.96] | 88 | 934 | 1.00 | 1.00 | 0.95 | 0.90 | 0.53 | 1.00 |
| nli-deberta-v3-xsmall unguarded | 0.70 [0.58, 0.80] | 0.74 [0.60, 0.87] | 88 | 934 | 1.00 | 1.00 | 0.95 | 0.75 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.80 [0.69, 0.89] | 0.79 [0.67, 0.90] | 126 | 1372 | 1.00 | 1.00 | 0.85 | 0.85 | 0.53 | 1.00 |
| nli-deberta-v3-small legacy | 0.80 [0.69, 0.89] | 0.79 [0.67, 0.90] | 126 | 1372 | 1.00 | 1.00 | 0.85 | 0.85 | 0.53 | 1.00 |
| nli-deberta-v3-small unguarded | 0.66 [0.55, 0.78] | 0.66 [0.53, 0.80] | 126 | 1372 | 1.00 | 1.00 | 0.85 | 0.70 | 0.13 | 1.00 |
