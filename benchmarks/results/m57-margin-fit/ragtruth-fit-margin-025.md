# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `ff77a830d47f1a566e174de9eb6b76f48f87f9bb`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.25)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.686 [0.655, 0.715] |
| Sentence AUROC (checkable) | 0.758 [0.729, 0.785] |
| Supported-verdict coverage | 0.833 [0.806, 0.858] |
| Supported-verdict risk | 0.056 [0.041, 0.071] |
| Primary responses released / errors | 218 / 8 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.065 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.672 [0.637, 0.704] |
| Control: answer AUROC within generating model | 0.618 [0.581, 0.652] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 905 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 414 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.85 | 0.803 [0.733, 0.859] | 0.047 [0.037, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.710 [0.607, 0.810] |
| gpt-4-0613 | 265 | 9 | 0.511 [0.328, 0.683] |
| llama-2-13b-chat | 265 | 108 | 0.614 [0.543, 0.683] |
| llama-2-70b-chat | 265 | 76 | 0.615 [0.545, 0.689] |
| llama-2-7b-chat | 265 | 120 | 0.557 [0.484, 0.622] |
| mistral-7B-instruct | 265 | 100 | 0.678 [0.609, 0.740] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1402 | 113 | 0.882 | 0.081 |
| 0.1 | 1402 | 113 | 0.882 | 0.081 |
| 0.15 | 1402 | 113 | 0.882 | 0.081 |
| 0.2 | 1402 | 113 | 0.882 | 0.081 |
| 0.25 | 1402 | 113 | 0.882 | 0.081 |
| 0.3 | 1402 | 113 | 0.882 | 0.081 |
| 0.35 | 1402 | 113 | 0.882 | 0.081 |
| 0.4 | 1402 | 113 | 0.882 | 0.081 |
| 0.45 | 1402 | 113 | 0.882 | 0.081 |
| 0.5 | 1402 | 113 | 0.882 | 0.081 |
| 0.55 | 1395 | 105 | 0.877 | 0.075 |
| 0.6 | 1374 | 94 | 0.864 | 0.068 |
| 0.65 | 1360 | 87 | 0.855 | 0.064 |
| 0.7 | 1340 | 80 | 0.843 | 0.060 |
| 0.75 | 1324 | 74 | 0.833 | 0.056 |
| 0.8 | 1305 | 67 | 0.821 | 0.051 |
| 0.85 | 1277 | 60 | 0.803 | 0.047 |
| 0.9 | 1239 | 46 | 0.779 | 0.037 |
| 0.95 | 1155 | 30 | 0.726 | 0.026 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1324 | 74 | 0.833 | 0.056 |
| 0.1 | 1324 | 74 | 0.833 | 0.056 |
| 0.15 | 1324 | 74 | 0.833 | 0.056 |
| 0.2 | 1324 | 74 | 0.833 | 0.056 |
| 0.25 | 1324 | 74 | 0.833 | 0.056 |
| 0.3 | 1324 | 74 | 0.833 | 0.056 |
| 0.35 | 1324 | 74 | 0.833 | 0.056 |
| 0.4 | 1324 | 74 | 0.833 | 0.056 |
| 0.45 | 1324 | 74 | 0.833 | 0.056 |
| 0.5 | 1324 | 74 | 0.833 | 0.056 |
| 0.55 | 1324 | 74 | 0.833 | 0.056 |
| 0.6 | 1324 | 74 | 0.833 | 0.056 |
| 0.65 | 1324 | 74 | 0.833 | 0.056 |
| 0.7 | 1324 | 74 | 0.833 | 0.056 |
| 0.75 | 1324 | 74 | 0.833 | 0.056 |
| 0.8 | 1305 | 67 | 0.821 | 0.051 |
| 0.85 | 1277 | 60 | 0.803 | 0.047 |
| 0.9 | 1239 | 46 | 0.779 | 0.037 |
| 0.95 | 1155 | 30 | 0.726 | 0.026 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |
