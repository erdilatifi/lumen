# Bake-off v2

Fit sample: 198 answers in 33 RAGTruth groups, 1265 sentences, 94 RAGTruth-unsupported. Label type: human-labelled (RAGTruth annotators), fit split, registered sample. 95% cluster-bootstrap intervals over groups (2000 resamples, seed 7).

| Backend | Sentence AUROC | AURC | Guarded AUROC | AUROC gain vs base | AURC change vs base | Missing |
| --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 0.720 [0.679, 0.768] | 0.031 [0.018, 0.048] | 0.718 [0.677, 0.766] | base | base | 8 |
| nli-deberta-v3-small | 0.745 [0.699, 0.793] | 0.028 [0.015, 0.045] | 0.746 [0.701, 0.794] | 0.025 [-0.016, 0.071] | -0.003 [-0.009, 0.002] | 8 |
| lexical | 0.708 [0.636, 0.766] | 0.032 [0.022, 0.045] | 0.711 [0.645, 0.766] | -0.012 [-0.097, 0.054] | 0.001 [-0.009, 0.011] | 8 |

Cost, label type measured:

| Backend | p50 ms | p95 ms | Sentences/s | Peak working set | Disk | Weights |
| --- | --- | --- | --- | --- | --- | --- |
| nli-deberta-v3-xsmall | 3275.8 | 6842.6 | 1.8 | 0.47 GB | 91 MB | int8 |
| nli-deberta-v3-small | 5635.0 | 13908.6 | 1.0 | 0.69 GB | 173 MB | int8 |
| lexical | 10.4 | 33.8 | 505.6 | 0.02 GB | 0 MB | none |

Typed-guard false fires on human-supported sentences:

- nli-deberta-v3-xsmall: 5 of 1163 (0.43% [0.18, 1.00]), within the 2% limit; 2 fires on RAGTruth-unsupported sentences.
- nli-deberta-v3-small: 5 of 1163 (0.43% [0.18, 1.00]), within the 2% limit; 3 fires on RAGTruth-unsupported sentences.

## Default-backend rule

nli-deberta-v3-xsmall stays the default: nli-deberta-v3-small does not clear step 4.

- nli-deberta-v3-small: peak 0.69 GB (ok), p50 5635.0 ms against 13103.2 ms allowed (ok)
- nli-deberta-v3-small: paired AUROC gain interval at two-sided level 1 - 0.05/1: [-0.016, 0.071]; AURC 0.0279 against 0.0312
