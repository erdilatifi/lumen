# m7-optimize

NSGA-style search on dev rows of the wide dump (dense/keyword 100, rerank top 60). Latency is modelled from medians of the dump: engine base plus a per-pair rerank cost. Points are scored on held-out rows.

Searched 813 configurations on 366 dev cases; 158 on the Pareto front.
Latency model: 12.3 ms base + 72.1 ms per reranked pair.

Knee: `convex a0.50 d40 f20 t2000`

| Split | Set | Config | Recall@budget | nDCG@10 | MRR | Tokens | Latency ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| heldout | rust-learner-60 | baseline | 0.763 | 0.537 | 0.516 | 2055 | 12 |
| heldout | rust-learner-60 | knee | 0.763 | 0.538 | 0.523 | 2060 | 12 |
| dev | rust-synth-300 | baseline | 0.898 | 0.707 | 0.707 | 2070 | 12 |
| dev | rust-synth-300 | knee | 0.908 | 0.720 | 0.723 | 2073 | 12 |
| heldout | rust-synth-300 | baseline | 0.839 | 0.691 | 0.718 | 2071 | 12 |
| heldout | rust-synth-300 | knee | 0.830 | 0.701 | 0.741 | 2086 | 12 |
| dev | rmcp-synth-300 | baseline | 0.826 | 0.622 | 0.610 | 1963 | 12 |
| dev | rmcp-synth-300 | knee | 0.823 | 0.631 | 0.626 | 1955 | 12 |
| heldout | rmcp-synth-300 | baseline | 0.750 | 0.497 | 0.488 | 1950 | 12 |
| heldout | rmcp-synth-300 | knee | 0.756 | 0.504 | 0.503 | 1954 | 12 |

- rust-learner-60 held-out recall delta (knee - baseline): 0.000 [0.000, 0.000] n=53
- rust-learner-60 held-out ndcg delta (knee - baseline): 0.000 [-0.019, 0.017] n=53
- rust-learner-60 held-out tokens delta (knee - baseline): 4.962 [-11.246, 21.076] n=53
- rust-synth-300 held-out recall delta (knee - baseline): -0.009 [-0.028, 0.000] n=56
- rust-synth-300 held-out ndcg delta (knee - baseline): 0.009 [-0.005, 0.026] n=56
- rust-synth-300 held-out tokens delta (knee - baseline): 15.089 [-2.983, 33.161] n=56
- rmcp-synth-300 held-out recall delta (knee - baseline): 0.006 [-0.024, 0.038] n=118
- rmcp-synth-300 held-out ndcg delta (knee - baseline): 0.006 [-0.013, 0.025] n=118
- rmcp-synth-300 held-out tokens delta (knee - baseline): 3.915 [-5.958, 13.932] n=118
