# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `810b8d51283c6054625510c42c991eb2cf83a914`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.05)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.686 [0.654, 0.715] |
| Sentence AUROC (checkable) | 0.758 [0.729, 0.785] |
| Supported-verdict coverage | 0.875 [0.853, 0.897] |
| Supported-verdict risk | 0.074 [0.057, 0.092] |
| Primary responses released / errors | 228 / 10 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.073 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.672 [0.638, 0.704] |
| Control: answer AUROC within generating model | 0.619 [0.582, 0.653] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 903 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 413 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.85 | 0.801 [0.738, 0.859] | 0.046 [0.037, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.712 [0.609, 0.811] |
| gpt-4-0613 | 265 | 9 | 0.514 [0.332, 0.685] |
| llama-2-13b-chat | 265 | 108 | 0.612 [0.539, 0.681] |
| llama-2-70b-chat | 265 | 76 | 0.617 [0.546, 0.690] |
| llama-2-7b-chat | 265 | 120 | 0.558 [0.485, 0.623] |
| mistral-7B-instruct | 265 | 100 | 0.681 [0.612, 0.743] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1402 | 111 | 0.882 | 0.079 |
| 0.1 | 1402 | 111 | 0.882 | 0.079 |
| 0.15 | 1402 | 111 | 0.882 | 0.079 |
| 0.2 | 1402 | 111 | 0.882 | 0.079 |
| 0.25 | 1402 | 111 | 0.882 | 0.079 |
| 0.3 | 1402 | 111 | 0.882 | 0.079 |
| 0.35 | 1402 | 111 | 0.882 | 0.079 |
| 0.4 | 1402 | 111 | 0.882 | 0.079 |
| 0.45 | 1402 | 111 | 0.882 | 0.079 |
| 0.5 | 1402 | 111 | 0.882 | 0.079 |
| 0.55 | 1392 | 103 | 0.875 | 0.074 |
| 0.6 | 1373 | 96 | 0.864 | 0.070 |
| 0.65 | 1360 | 87 | 0.855 | 0.064 |
| 0.7 | 1337 | 79 | 0.841 | 0.059 |
| 0.75 | 1318 | 73 | 0.829 | 0.055 |
| 0.8 | 1298 | 68 | 0.816 | 0.052 |
| 0.85 | 1274 | 59 | 0.801 | 0.046 |
| 0.9 | 1233 | 45 | 0.775 | 0.036 |
| 0.95 | 1151 | 30 | 0.724 | 0.026 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1392 | 103 | 0.875 | 0.074 |
| 0.1 | 1392 | 103 | 0.875 | 0.074 |
| 0.15 | 1392 | 103 | 0.875 | 0.074 |
| 0.2 | 1392 | 103 | 0.875 | 0.074 |
| 0.25 | 1392 | 103 | 0.875 | 0.074 |
| 0.3 | 1392 | 103 | 0.875 | 0.074 |
| 0.35 | 1392 | 103 | 0.875 | 0.074 |
| 0.4 | 1392 | 103 | 0.875 | 0.074 |
| 0.45 | 1392 | 103 | 0.875 | 0.074 |
| 0.5 | 1392 | 103 | 0.875 | 0.074 |
| 0.55 | 1392 | 103 | 0.875 | 0.074 |
| 0.6 | 1373 | 96 | 0.864 | 0.070 |
| 0.65 | 1360 | 87 | 0.855 | 0.064 |
| 0.7 | 1337 | 79 | 0.841 | 0.059 |
| 0.75 | 1318 | 73 | 0.829 | 0.055 |
| 0.8 | 1298 | 68 | 0.816 | 0.052 |
| 0.85 | 1274 | 59 | 0.801 | 0.046 |
| 0.9 | 1233 | 45 | 0.775 | 0.036 |
| 0.95 | 1151 | 30 | 0.724 | 0.026 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |
