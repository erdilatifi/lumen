# Certificate coverage simulation

Commit `66e1c70`, 10000 runs per setting, population 50000 answers, total wall time 490 s. Constructed populations, measured coverage.

Verdict: `{"accepted":true,"coverage_rule":true,"no_uninformative_setting":true,"power_rule":true}`

## Settings

| Setting | Acceptance | Noncoverage | 99.9% upper | δ | Pass | Certified | Median τ | Past dip | n_total | Mean target | Floor / limit | Wall s |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| certified / informative / none | yes | 0.00% | 0.07% | 0.05 | yes | 89.92% | 0.80 | 88.23% | 1044 | 0.0479 | 0.0075 / 0.0144 | 6.6 |
| certified / informative / independent | yes | 0.00% | 0.07% | 0.05 | yes | 89.08% | 0.80 | 86.29% | 1169 | 0.0437 | 0.0074 / 0.0132 | 7.2 |
| certified / informative / correlated | yes | 0.00% | 0.07% | 0.05 | yes | 88.52% | 0.85 | 84.26% | 1257 | 0.0405 | 0.0074 / 0.0122 | 7.9 |
| certified / within-answer correlated / none | yes | 0.00% | 0.07% | 0.05 | yes | 56.47% | 0.90 | 24.85% | 2241 | 0.0479 | 0.0090 / 0.0144 | 8.2 |
| certified / within-answer correlated / independent | yes | 0.00% | 0.07% | 0.05 | yes | 57.02% | 0.90 | 23.77% | 2731 | 0.0438 | 0.0089 / 0.0132 | 10.1 |
| certified / within-answer correlated / correlated | yes | 0.00% | 0.07% | 0.05 | yes | 50.92% | 0.90 | 19.37% | 2905 | 0.0405 | 0.0089 / 0.0122 | 10.9 |
| certified / null / none | yes | 0.74% | 1.04% | 0.05 | yes | 0.74% | 0.95 | 0.05% | 1050 | 0.0479 | 0.0074 / 0.0144 | 3.6 |
| certified / null / independent | yes | 0.39% | 0.62% | 0.05 | yes | 0.39% | 0.95 | 0.02% | 1163 | 0.0437 | 0.0074 / 0.0132 | 4.0 |
| certified / null / correlated | yes | 0.38% | 0.61% | 0.05 | yes | 0.38% | 0.95 | 0.03% | 1252 | 0.0406 | 0.0074 / 0.0122 | 4.4 |
| high / informative / none | yes | 0.00% | 0.07% | 0.01 | yes | 83.07% | 0.85 | 81.45% | 6703 | 0.0098 | 0.0019 / 0.0029 | 28.8 |
| high / informative / independent | yes | 0.00% | 0.07% | 0.01 | yes | 76.65% | 0.85 | 66.26% | 7303 | 0.0090 | 0.0019 / 0.0027 | 31.1 |
| high / informative / correlated | yes | 0.00% | 0.07% | 0.01 | yes | 69.73% | 0.85 | 56.94% | 7851 | 0.0084 | 0.0019 / 0.0025 | 32.9 |
| high / within-answer correlated / none | yes | 0.00% | 0.07% | 0.01 | yes | 64.90% | 0.85 | 39.54% | 15152 | 0.0098 | 0.0022 / 0.0029 | 48.4 |
| high / within-answer correlated / independent | yes | 0.00% | 0.07% | 0.01 | yes | 61.13% | 0.90 | 18.84% | 16474 | 0.0090 | 0.0022 / 0.0027 | 50.3 |
| high / within-answer correlated / correlated | yes | 0.00% | 0.07% | 0.01 | yes | 34.33% | 0.90 | 16.72% | 17608 | 0.0084 | 0.0023 / 0.0025 | 53.9 |
| high / null / none | yes | 0.13% | 0.28% | 0.01 | yes | 0.13% | 0.95 | 0.01% | 6620 | 0.0098 | 0.0019 / 0.0029 | 16.8 |
| high / null / independent | yes | 0.03% | 0.13% | 0.01 | yes | 0.03% | 0.95 | 0.00% | 7356 | 0.0090 | 0.0019 / 0.0027 | 18.9 |
| high / null / correlated | yes | 0.05% | 0.16% | 0.01 | yes | 0.05% | 0.95 | 0.00% | 7888 | 0.0084 | 0.0019 / 0.0025 | 20.3 |
| certified / dip / none | yes | 0.00% | 0.07% | 0.05 | yes | 92.60% | 0.90 | 0.00% | 1059 | 0.0479 | 0.0074 / 0.0144 | 5.2 |
| high / dip / none | yes | 0.00% | 0.07% | 0.01 | yes | 82.91% | 0.90 | 0.00% | 6707 | 0.0098 | 0.0019 / 0.0029 | 22.4 |
| certified / mondrian x3 / none | yes | 0.18% | 0.35% | 0.05 | yes | 47.77% | 0.85 | 34.73% | [1275,2688,1311] | 0.0473 | – / – | 23.3 |
| certified / informative / assumption broken (joint 20%, tiers 5%) | reported | 0.00% | 0.07% | 0.05 | yes | 89.70% | 0.80 | 87.89% | 1172 | 0.0437 | 0.0074 / 0.0132 | 7.2 |
| certified / within-answer correlated / cluster-sampled batch | reported | 0.00% | 0.07% | 0.05 | yes | 65.03% | 0.90 | 31.05% | 2595 | 0.0479 | 0.0089 / 0.0144 | 7.7 |

## Sentence-unit contrast

Within-answer correlated, m = 0, f = 0, τ = 0.75, n_total = 2419, 10000 runs, δ = 0.05. True sentence error rate 2.75%, true answer risk 5.00%. Sentence-unit Clopper-Pearson noncoverage 4.26% (99.9% upper 4.92%); answer-unit noncoverage 4.01% (99.9% upper 4.65%). Wall 4.2 s.

## E-process

| Preset | Streams × length | θ₀ | False alarms at p = α | 99.9% upper | δ | Alarm rate at p = 2α | Median labels to alarm | Wall s |
|---|---|---|---|---|---|---|---|---|
| certified | 10000 × 1000 | 0.06982 | 0.09% | 0.23% | 0.05 | 96.78% | 338 | 0.2 |
| high | 10000 × 1000 | 0.01499 | 0.00% | 0.07% | 0.01 | 6.55% | 742 | 0.3 |

## Confidence sequence

| Mean | Runs × steps | Time-uniform miscoverage | 99.9% upper | δ | Mean final width | Wall s |
|---|---|---|---|---|---|---|
| 0.0 | 1000 × 1000 | 0.00% | 0.69% | 0.05 | 0.0075 | 18.3 |
| 0.01 | 1000 × 1000 | 0.50% | 1.64% | 0.05 | 0.0195 | 18.2 |
| 0.3 | 1000 × 1000 | 2.90% | 4.93% | 0.05 | 0.1180 | 18.1 |
