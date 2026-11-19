# m15-autolab-rust

Successive halving (50, 150, all) over the query-time pipelines on rust g1 dev.

## rust-learner-60 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/hybrid | 23 | 0.850 | 6 | — | — | yes | no |
| default/pack-mmr-05 | 23 | 0.850 | 12 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 23 | 0.850 | 12 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-09 | 23 | 0.850 | 13 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/probe-rrf10 | 23 | 0.850 | 21 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/probe-rrf60 | 23 | 0.826 | 6 | -0.024 [-0.130, +0.060] | 1.000 | no | no |
| default/probe-deep | 23 | 0.806 | 10 | -0.043 [-0.130, +0.000] | 1.000 | no | no |
| default/probe-rerank40 | 23 | 0.806 | 2385 | -0.043 [-0.130, +0.000] | 1.000 | no | no |
| default/pack-submodular | 23 | 0.761 | 11 | -0.089 [-0.225, +0.020] | 0.250 | no | no |

## rust-synth-300 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/probe-rerank40 | 62 | 0.909 | 1479 | +0.004 [-0.065, +0.071] | 1.000 | yes | no |
| default/hybrid | 62 | 0.905 | 15 | — | — | no | no |
| default/pack-mmr-05 | 62 | 0.905 | 20 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 62 | 0.905 | 13 | +0.000 [+0.000, +0.000] | 1.000 | yes | no |
| default/pack-mmr-09 | 50 | 0.902 | 11 | +0.000 [+0.000, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-deep | 50 | 0.894 | 12 | -0.008 [-0.024, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-rrf10 | 50 | 0.894 | 6 | -0.008 [-0.024, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-rrf60 | 50 | 0.869 | 6 | -0.033 [-0.086, +0.000] | 0.496 | pruned at 50 | no |
| default/pack-submodular | 50 | 0.661 | 10 | -0.241 [-0.360, -0.134] | 0.000 | pruned at 50 | no |
