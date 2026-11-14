# verifier-bakeoff-llm

100 claims. Labels written by an LLM without seeing the construction labels; not human labels.

| Verifier | κ 3-class | κ supported vs not | p50 ms | p95 ms | exact | trimmed | partial | negated | swapped | foreign |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lexical | 0.37 [0.25, 0.48] | 0.28 [0.17, 0.40] | 1 | 3 | 1.00 | 0.93 | 0.60 | 0.00 | 0.13 | 1.00 |
| nli-deberta-v3-xsmall | 0.68 [0.56, 0.80] | 0.72 [0.58, 0.84] | 317 | 1379 | 1.00 | 0.93 | 1.00 | 0.70 | 0.07 | 1.00 |
| nli-deberta-v3-small | 0.62 [0.50, 0.74] | 0.62 [0.47, 0.76] | 328 | 1393 | 0.90 | 0.93 | 0.90 | 0.70 | 0.07 | 1.00 |
