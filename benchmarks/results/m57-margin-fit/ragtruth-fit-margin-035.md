# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `ff77a830d47f1a566e174de9eb6b76f48f87f9bb`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.35)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.686 [0.655, 0.715] |
| Sentence AUROC (checkable) | 0.758 [0.728, 0.785] |
| Supported-verdict coverage | 0.806 [0.779, 0.834] |
| Supported-verdict risk | 0.048 [0.034, 0.064] |
| Primary responses released / errors | 211 / 5 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.049 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.673 [0.638, 0.704] |
| Control: answer AUROC within generating model | 0.619 [0.582, 0.653] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 902 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 413 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.85 | 0.806 [0.734, 0.861] | 0.048 [0.037, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.712 [0.609, 0.811] |
| gpt-4-0613 | 265 | 9 | 0.515 [0.333, 0.685] |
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
| 0.6 | 1376 | 96 | 0.865 | 0.070 |
| 0.65 | 1363 | 87 | 0.857 | 0.064 |
| 0.7 | 1341 | 79 | 0.843 | 0.059 |
| 0.75 | 1323 | 74 | 0.832 | 0.056 |
| 0.8 | 1305 | 68 | 0.821 | 0.052 |
| 0.85 | 1282 | 62 | 0.806 | 0.048 |
| 0.9 | 1241 | 47 | 0.781 | 0.038 |
| 0.95 | 1161 | 32 | 0.730 | 0.028 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1282 | 62 | 0.806 | 0.048 |
| 0.1 | 1282 | 62 | 0.806 | 0.048 |
| 0.15 | 1282 | 62 | 0.806 | 0.048 |
| 0.2 | 1282 | 62 | 0.806 | 0.048 |
| 0.25 | 1282 | 62 | 0.806 | 0.048 |
| 0.3 | 1282 | 62 | 0.806 | 0.048 |
| 0.35 | 1282 | 62 | 0.806 | 0.048 |
| 0.4 | 1282 | 62 | 0.806 | 0.048 |
| 0.45 | 1282 | 62 | 0.806 | 0.048 |
| 0.5 | 1282 | 62 | 0.806 | 0.048 |
| 0.55 | 1282 | 62 | 0.806 | 0.048 |
| 0.6 | 1282 | 62 | 0.806 | 0.048 |
| 0.65 | 1282 | 62 | 0.806 | 0.048 |
| 0.7 | 1282 | 62 | 0.806 | 0.048 |
| 0.75 | 1282 | 62 | 0.806 | 0.048 |
| 0.8 | 1282 | 62 | 0.806 | 0.048 |
| 0.85 | 1282 | 62 | 0.806 | 0.048 |
| 0.9 | 1241 | 47 | 0.781 | 0.038 |
| 0.95 | 1161 | 32 | 0.730 | 0.028 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |
