# rust-synth-stage1-rerank40

Data source: **synthetic**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| default/probe-rerank40 | 0.876 [0.793, 0.947] | 0.731 [0.631, 0.824] | 0.618 [0.513, 0.722] | 0.632 [0.540, 0.723] | 2202 |
| default/hybrid | 0.845 [0.751, 0.928] | 0.738 [0.638, 0.833] | 0.707 [0.604, 0.805] | 0.671 [0.576, 0.764] | 9 |
