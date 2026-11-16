# rust-learner-stage1-rerank40

Data source: **llm-written**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| default/probe-rerank40 | 0.775 [0.663, 0.877] | 0.620 [0.513, 0.728] | 0.542 [0.432, 0.653] | 0.541 [0.445, 0.636] | 2127 |
| default/hybrid | 0.728 [0.614, 0.839] | 0.614 [0.498, 0.728] | 0.566 [0.448, 0.682] | 0.555 [0.445, 0.661] | 11 |
