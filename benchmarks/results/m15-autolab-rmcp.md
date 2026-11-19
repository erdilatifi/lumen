# m15-autolab-rmcp

Successive halving (50, 150, all) over the query-time pipelines on rmcp g3 dev.

## rmcp-synth-300 dev

| Arm | Questions | Recall@budget | p95 ms | Δ recall vs baseline on its questions [95% CI] | raw p | Pareto | BH winner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| default/hybrid | 199 | 0.803 | 9 | — | — | yes | no |
| default/pack-mmr-09 | 199 | 0.803 | 12 | +0.000 [+0.000, +0.000] | 1.000 | no | no |
| default/pack-mmr-07 | 150 | 0.794 | 10 | -0.007 [-0.020, +0.000] | 0.504 | pruned at 150 | no |
| default/pack-mmr-05 | 150 | 0.789 | 10 | -0.012 [-0.040, +0.012] | 0.437 | pruned at 150 | no |
| default/probe-deep | 50 | 0.906 | 11 | +0.000 [+0.000, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-rrf10 | 50 | 0.906 | 5 | +0.000 [+0.000, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-rrf60 | 50 | 0.898 | 5 | -0.008 [-0.024, +0.000] | 1.000 | pruned at 50 | no |
| default/probe-rerank40 | 50 | 0.860 | 1868 | -0.046 [-0.106, +0.002] | 0.128 | pruned at 50 | no |
| default/pack-submodular | 50 | 0.824 | 8 | -0.082 [-0.168, -0.014] | 0.065 | pruned at 50 | no |
