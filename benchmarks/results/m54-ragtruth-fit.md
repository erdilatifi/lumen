# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `972b4a9749e4ddf7a1b271a03bcc881ae24cbb42`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.45)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.696 [0.666, 0.726] |
| Sentence AUROC (checkable) | 0.765 [0.739, 0.789] |
| Supported-verdict coverage | 0.713 [0.680, 0.745] |
| Supported-verdict risk | 0.023 [0.013, 0.034] |
| Primary responses released / errors | 186 / 1 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.025 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.682 [0.649, 0.714] |
| Control: answer AUROC within generating model | 0.625 [0.590, 0.659] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 934 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 418 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.75 | 0.814 [0.753, 0.864] | 0.049 [0.039, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.698 [0.593, 0.801] |
| gpt-4-0613 | 265 | 9 | 0.485 [0.303, 0.656] |
| llama-2-13b-chat | 265 | 108 | 0.608 [0.538, 0.681] |
| llama-2-70b-chat | 265 | 76 | 0.656 [0.585, 0.728] |
| llama-2-7b-chat | 265 | 120 | 0.552 [0.482, 0.621] |
| mistral-7B-instruct | 265 | 100 | 0.689 [0.618, 0.755] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1377 | 94 | 0.866 | 0.068 |
| 0.1 | 1377 | 94 | 0.866 | 0.068 |
| 0.15 | 1377 | 94 | 0.866 | 0.068 |
| 0.2 | 1377 | 94 | 0.866 | 0.068 |
| 0.25 | 1377 | 94 | 0.866 | 0.068 |
| 0.3 | 1377 | 94 | 0.866 | 0.068 |
| 0.35 | 1377 | 94 | 0.866 | 0.068 |
| 0.4 | 1377 | 94 | 0.866 | 0.068 |
| 0.45 | 1377 | 94 | 0.866 | 0.068 |
| 0.5 | 1377 | 94 | 0.866 | 0.068 |
| 0.55 | 1369 | 89 | 0.861 | 0.065 |
| 0.6 | 1351 | 82 | 0.850 | 0.061 |
| 0.65 | 1335 | 75 | 0.840 | 0.056 |
| 0.7 | 1313 | 68 | 0.826 | 0.052 |
| 0.75 | 1295 | 63 | 0.814 | 0.049 |
| 0.8 | 1281 | 58 | 0.806 | 0.045 |
| 0.85 | 1253 | 52 | 0.788 | 0.042 |
| 0.9 | 1220 | 40 | 0.767 | 0.033 |
| 0.95 | 1133 | 26 | 0.713 | 0.023 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1133 | 26 | 0.713 | 0.023 |
| 0.1 | 1133 | 26 | 0.713 | 0.023 |
| 0.15 | 1133 | 26 | 0.713 | 0.023 |
| 0.2 | 1133 | 26 | 0.713 | 0.023 |
| 0.25 | 1133 | 26 | 0.713 | 0.023 |
| 0.3 | 1133 | 26 | 0.713 | 0.023 |
| 0.35 | 1133 | 26 | 0.713 | 0.023 |
| 0.4 | 1133 | 26 | 0.713 | 0.023 |
| 0.45 | 1133 | 26 | 0.713 | 0.023 |
| 0.5 | 1133 | 26 | 0.713 | 0.023 |
| 0.55 | 1133 | 26 | 0.713 | 0.023 |
| 0.6 | 1133 | 26 | 0.713 | 0.023 |
| 0.65 | 1133 | 26 | 0.713 | 0.023 |
| 0.7 | 1133 | 26 | 0.713 | 0.023 |
| 0.75 | 1133 | 26 | 0.713 | 0.023 |
| 0.8 | 1133 | 26 | 0.713 | 0.023 |
| 0.85 | 1133 | 26 | 0.713 | 0.023 |
| 0.9 | 1133 | 26 | 0.713 | 0.023 |
| 0.95 | 1133 | 26 | 0.713 | 0.023 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |
