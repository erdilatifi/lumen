# m15-pack-rmcp

Packing objectives against rank packing, every arm on every rmcp g3 dev question.

## rmcp-synth-300 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/hybrid | 199 | 0.803 | 9 | — | — | yes | no |
| default/pack-mmr-09 | 199 | 0.803 | 13 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 199 | 0.791 | 11 | -0.012 [-0.028, -0.000] | 0.124 | no | no |
| default/pack-mmr-05 | 199 | 0.784 | 10 | -0.020 [-0.044, +0.002] | 0.104 | no | no |
| default/pack-submodular | 199 | 0.667 | 8 | -0.136 [-0.190, -0.083] | 0.000 | yes | no |
