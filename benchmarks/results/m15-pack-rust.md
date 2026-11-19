# m15-pack-rust

Packing objectives against rank packing, every arm on every rust g1 dev question.

## rust-learner-60 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/hybrid | 23 | 0.850 | 6 | — | — | yes | no |
| default/pack-mmr-05 | 23 | 0.850 | 8 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 23 | 0.850 | 7 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-09 | 23 | 0.850 | 7 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-submodular | 23 | 0.761 | 6 | -0.089 [-0.225, +0.020] | 0.250 | no | no |

## rust-synth-300 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/hybrid | 62 | 0.905 | 9 | — | — | yes | no |
| default/pack-mmr-05 | 62 | 0.905 | 11 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 62 | 0.905 | 10 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-09 | 62 | 0.905 | 11 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-submodular | 62 | 0.694 | 9 | -0.211 [-0.312, -0.114] | 0.000 | no | no |
