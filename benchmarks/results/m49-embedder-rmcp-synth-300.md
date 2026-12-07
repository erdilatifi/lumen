# m49-embedder-rmcp-synth-300

Data source: **synthetic**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| commercial/hybrid | 0.917 [0.806, 1.000] | 0.694 [0.569, 0.810] | 0.630 [0.506, 0.749] | 0.688 [0.579, 0.790] | 47 |
| default/hybrid | 0.889 [0.778, 0.972] | 0.696 [0.564, 0.820] | 0.657 [0.523, 0.784] | 0.697 [0.579, 0.808] | 42 |
| commercial/dense | 0.849 [0.727, 0.949] | 0.641 [0.521, 0.764] | 0.564 [0.446, 0.682] | 0.616 [0.507, 0.722] | 5 |
| default/dense | 0.766 [0.627, 0.890] | 0.624 [0.484, 0.759] | 0.573 [0.444, 0.699] | 0.600 [0.474, 0.722] | 5 |

Paired against `default/hybrid` on 36 shared questions (recall_at_budget); sign-flip permutation p, Benjamini-Hochberg at q=0.10.

| Config | Delta [95%] | p | MDE | Verdict |
| --- | --- | --- | --- | --- |
| commercial/dense | -0.039 [-0.167, +0.083] | 0.692 | 0.179 | not distinguishable |
| commercial/hybrid | +0.028 [+0.000, +0.083] | 1.000 | 0.078 | not distinguishable |
| default/dense | -0.123 [-0.235, -0.027] | 0.062 | 0.151 | not distinguishable |
