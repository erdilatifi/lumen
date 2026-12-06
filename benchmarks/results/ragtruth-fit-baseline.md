# RAGTruth QA fit-split baseline

Label type: external human-labelled, exploratory. Split: fit only. Input sha256 `c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af`, commit `ff211ef948c2cb9edc8488ab0030cc3fb1f42721`. Intervals are 95% cluster-bootstrap intervals over question groups (2000 resamples, seed 7). Largest share of resamples dropped as undefined, among reported intervals: 0.000 (`/nli/verdict_point/risk_ci`).

## nli: nli-deberta-v3-xsmall (margin 0.45)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.694 [0.664, 0.723] |
| Sentence AUROC (checkable) | 0.764 [0.738, 0.788] |
| Supported-verdict coverage | 0.718 [0.687, 0.750] |
| Supported-verdict risk | 0.025 [0.014, 0.036] |
| Primary responses released / errors | 186 / 1 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.025 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.680 [0.646, 0.711] |
| Control: answer AUROC within generating model | 0.623 [0.588, 0.657] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 939 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 417 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.75 | 0.818 [0.757, 0.861] | 0.048 [0.042, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.694 [0.590, 0.796] |
| gpt-4-0613 | 265 | 9 | 0.449 [0.269, 0.628] |
| llama-2-13b-chat | 265 | 108 | 0.610 [0.539, 0.680] |
| llama-2-70b-chat | 265 | 76 | 0.646 [0.574, 0.718] |
| llama-2-7b-chat | 265 | 120 | 0.557 [0.487, 0.625] |
| mistral-7B-instruct | 265 | 100 | 0.692 [0.622, 0.755] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1378 | 96 | 0.867 | 0.070 |
| 0.1 | 1378 | 96 | 0.867 | 0.070 |
| 0.15 | 1378 | 96 | 0.867 | 0.070 |
| 0.2 | 1378 | 96 | 0.867 | 0.070 |
| 0.25 | 1378 | 96 | 0.867 | 0.070 |
| 0.3 | 1378 | 96 | 0.867 | 0.070 |
| 0.35 | 1378 | 96 | 0.867 | 0.070 |
| 0.4 | 1378 | 96 | 0.867 | 0.070 |
| 0.45 | 1378 | 96 | 0.867 | 0.070 |
| 0.5 | 1378 | 96 | 0.867 | 0.070 |
| 0.55 | 1365 | 91 | 0.858 | 0.067 |
| 0.6 | 1347 | 83 | 0.847 | 0.062 |
| 0.65 | 1334 | 74 | 0.839 | 0.055 |
| 0.7 | 1318 | 68 | 0.829 | 0.052 |
| 0.75 | 1301 | 63 | 0.818 | 0.048 |
| 0.8 | 1283 | 58 | 0.807 | 0.045 |
| 0.85 | 1257 | 51 | 0.791 | 0.041 |
| 0.9 | 1217 | 41 | 0.765 | 0.034 |
| 0.95 | 1143 | 28 | 0.719 | 0.024 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1142 | 28 | 0.718 | 0.025 |
| 0.1 | 1142 | 28 | 0.718 | 0.025 |
| 0.15 | 1142 | 28 | 0.718 | 0.025 |
| 0.2 | 1142 | 28 | 0.718 | 0.025 |
| 0.25 | 1142 | 28 | 0.718 | 0.025 |
| 0.3 | 1142 | 28 | 0.718 | 0.025 |
| 0.35 | 1142 | 28 | 0.718 | 0.025 |
| 0.4 | 1142 | 28 | 0.718 | 0.025 |
| 0.45 | 1142 | 28 | 0.718 | 0.025 |
| 0.5 | 1142 | 28 | 0.718 | 0.025 |
| 0.55 | 1142 | 28 | 0.718 | 0.025 |
| 0.6 | 1142 | 28 | 0.718 | 0.025 |
| 0.65 | 1142 | 28 | 0.718 | 0.025 |
| 0.7 | 1142 | 28 | 0.718 | 0.025 |
| 0.75 | 1142 | 28 | 0.718 | 0.025 |
| 0.8 | 1142 | 28 | 0.718 | 0.025 |
| 0.85 | 1142 | 28 | 0.718 | 0.025 |
| 0.9 | 1142 | 28 | 0.718 | 0.025 |
| 0.95 | 1142 | 28 | 0.718 | 0.025 |
| 1.0 | 198 | 2 | 0.125 | 0.010 |

## lexical: lexical (margin 0.3)

1590 answers in 264 groups; 11356 sentences, 11256 checkable.

| Metric | Value |
| --- | --- |
| Hallucinated answer share | 0.272 [0.245, 0.299] |
| Unsupported sentence share | 0.083 [0.070, 0.097] |
| Answer AUROC | 0.654 [0.624, 0.682] |
| Sentence AUROC (checkable) | 0.747 [0.721, 0.773] |
| Supported-verdict coverage | 0.461 [0.422, 0.498] |
| Supported-verdict risk | 0.020 [0.009, 0.034] |
| Primary responses released / errors | 117 / 0 |
| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | 0.025 |
| Control: shorter answer by sentence count, AUROC | 0.675 [0.640, 0.709] |
| Control: shorter answer by characters, AUROC | 0.700 [0.668, 0.731] |
| Control: answer AUROC within sentence-count bins | 0.643 [0.612, 0.671] |
| Control: answer AUROC within generating model | 0.560 [0.527, 0.594] |
| Unchecked sentences / labelled unsupported | 100 / 0 |
| Hallucinated answers with spans only in unchecked sentences | 0 |
| Clean answers below zero / no checkable | 927 / 0 of 1158 |
| Hallucinated answers below zero / no checkable | 415 / 0 of 432 |

Thresholds selected on fit (descriptive, not a guarantee):

| Target risk | Threshold | Coverage | Risk |
| --- | --- | --- | --- |
| 0.05 | 0.75 | 0.689 [0.636, 0.768] | 0.037 [0.032, 0.050] |
| 0.01 | none meets it | n/a | n/a |

Answer AUROC by generating model:

| Model | Answers | Hallucinated | AUROC |
| --- | --- | --- | --- |
| gpt-3.5-turbo-0613 | 265 | 19 | 0.679 [0.582, 0.763] |
| gpt-4-0613 | 265 | 9 | 0.427 [0.218, 0.650] |
| llama-2-13b-chat | 265 | 108 | 0.554 [0.490, 0.620] |
| llama-2-70b-chat | 265 | 76 | 0.541 [0.468, 0.611] |
| llama-2-7b-chat | 265 | 120 | 0.505 [0.447, 0.562] |
| mistral-7B-instruct | 265 | 100 | 0.627 [0.558, 0.695] |

Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, whatever its verdict. Lumen does not release answers this way today.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 1294 | 105 | 0.814 | 0.081 |
| 0.1 | 1294 | 105 | 0.814 | 0.081 |
| 0.15 | 1294 | 105 | 0.814 | 0.081 |
| 0.2 | 1294 | 105 | 0.814 | 0.081 |
| 0.25 | 1294 | 105 | 0.814 | 0.081 |
| 0.3 | 1294 | 105 | 0.814 | 0.081 |
| 0.35 | 1294 | 105 | 0.814 | 0.081 |
| 0.4 | 1294 | 105 | 0.814 | 0.081 |
| 0.45 | 1294 | 105 | 0.814 | 0.081 |
| 0.5 | 1294 | 105 | 0.814 | 0.081 |
| 0.55 | 1294 | 105 | 0.814 | 0.081 |
| 0.6 | 1294 | 105 | 0.814 | 0.081 |
| 0.65 | 1230 | 80 | 0.774 | 0.065 |
| 0.7 | 1163 | 61 | 0.731 | 0.052 |
| 0.75 | 1095 | 41 | 0.689 | 0.037 |
| 0.8 | 1002 | 32 | 0.630 | 0.032 |
| 0.85 | 864 | 22 | 0.543 | 0.025 |
| 0.9 | 756 | 15 | 0.475 | 0.020 |
| 0.95 | 655 | 13 | 0.412 | 0.020 |
| 1.0 | 649 | 13 | 0.408 | 0.020 |

Supported-only curve: released when a sentence with verdict `supported` has support at or above the threshold.

| Threshold | Released | Errors | Coverage | Risk |
| --- | --- | --- | --- | --- |
| 0.05 | 733 | 15 | 0.461 | 0.020 |
| 0.1 | 733 | 15 | 0.461 | 0.020 |
| 0.15 | 733 | 15 | 0.461 | 0.020 |
| 0.2 | 733 | 15 | 0.461 | 0.020 |
| 0.25 | 733 | 15 | 0.461 | 0.020 |
| 0.3 | 733 | 15 | 0.461 | 0.020 |
| 0.35 | 733 | 15 | 0.461 | 0.020 |
| 0.4 | 733 | 15 | 0.461 | 0.020 |
| 0.45 | 733 | 15 | 0.461 | 0.020 |
| 0.5 | 733 | 15 | 0.461 | 0.020 |
| 0.55 | 733 | 15 | 0.461 | 0.020 |
| 0.6 | 733 | 15 | 0.461 | 0.020 |
| 0.65 | 733 | 15 | 0.461 | 0.020 |
| 0.7 | 733 | 15 | 0.461 | 0.020 |
| 0.75 | 733 | 15 | 0.461 | 0.020 |
| 0.8 | 733 | 15 | 0.461 | 0.020 |
| 0.85 | 733 | 15 | 0.461 | 0.020 |
| 0.9 | 733 | 15 | 0.461 | 0.020 |
| 0.95 | 655 | 13 | 0.412 | 0.020 |
| 1.0 | 649 | 13 | 0.408 | 0.020 |
