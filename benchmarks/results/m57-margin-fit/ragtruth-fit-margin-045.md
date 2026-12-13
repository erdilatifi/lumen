# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `ff77a830d47f1a566e174de9eb6b76f48f87f9bb`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.45)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.686 [0.655, 0.715] |
| Sentence AUROC (checkable) | 0.758 [0.728, 0.785] |
| Supported-verdict coverage | 0.736 [0.706, 0.768] |
| Supported-verdict risk | 0.028 [0.017, 0.040] |
| Primary responses released / errors | 187 / 2 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.033 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.672 [0.638, 0.704] |
| Control: answer AUROC within generating model | 0.618 [0.581, 0.652] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 902 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 415 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.85 | 0.806 [0.736, 0.860] | 0.049 [0.036, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.710 [0.607, 0.810] |
| gpt-4-0613 | 265 | 9 | 0.512 [0.328, 0.683] |
| llama-2-13b-chat | 265 | 108 | 0.615 [0.543, 0.683] |
| llama-2-70b-chat | 265 | 76 | 0.615 [0.545, 0.689] |
| llama-2-7b-chat | 265 | 120 | 0.557 [0.484, 0.622] |
| mistral-7B-instruct | 265 | 100 | 0.678 [0.609, 0.741] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1403 | 113 | 0.882 | 0.081 |
| 0.1 | 1403 | 113 | 0.882 | 0.081 |
| 0.15 | 1403 | 113 | 0.882 | 0.081 |
| 0.2 | 1403 | 113 | 0.882 | 0.081 |
| 0.25 | 1403 | 113 | 0.882 | 0.081 |
| 0.3 | 1403 | 113 | 0.882 | 0.081 |
| 0.35 | 1403 | 113 | 0.882 | 0.081 |
| 0.4 | 1403 | 113 | 0.882 | 0.081 |
| 0.45 | 1403 | 113 | 0.882 | 0.081 |
| 0.5 | 1403 | 113 | 0.882 | 0.081 |
| 0.55 | 1396 | 105 | 0.878 | 0.075 |
| 0.6 | 1375 | 94 | 0.865 | 0.068 |
| 0.65 | 1361 | 87 | 0.856 | 0.064 |
| 0.7 | 1341 | 80 | 0.843 | 0.060 |
| 0.75 | 1325 | 74 | 0.833 | 0.056 |
| 0.8 | 1307 | 67 | 0.822 | 0.051 |
| 0.85 | 1281 | 63 | 0.806 | 0.049 |
| 0.9 | 1247 | 48 | 0.784 | 0.038 |
| 0.95 | 1171 | 33 | 0.736 | 0.028 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1171 | 33 | 0.736 | 0.028 |
| 0.1 | 1171 | 33 | 0.736 | 0.028 |
| 0.15 | 1171 | 33 | 0.736 | 0.028 |
| 0.2 | 1171 | 33 | 0.736 | 0.028 |
| 0.25 | 1171 | 33 | 0.736 | 0.028 |
| 0.3 | 1171 | 33 | 0.736 | 0.028 |
| 0.35 | 1171 | 33 | 0.736 | 0.028 |
| 0.4 | 1171 | 33 | 0.736 | 0.028 |
| 0.45 | 1171 | 33 | 0.736 | 0.028 |
| 0.5 | 1171 | 33 | 0.736 | 0.028 |
| 0.55 | 1171 | 33 | 0.736 | 0.028 |
| 0.6 | 1171 | 33 | 0.736 | 0.028 |
| 0.65 | 1171 | 33 | 0.736 | 0.028 |
| 0.7 | 1171 | 33 | 0.736 | 0.028 |
| 0.75 | 1171 | 33 | 0.736 | 0.028 |
| 0.8 | 1171 | 33 | 0.736 | 0.028 |
| 0.85 | 1171 | 33 | 0.736 | 0.028 |
| 0.9 | 1171 | 33 | 0.736 | 0.028 |
| 0.95 | 1171 | 33 | 0.736 | 0.028 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |
