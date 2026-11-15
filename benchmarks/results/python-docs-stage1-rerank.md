# python-docs-stage1-rerank

Data source: **llm-written**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| default/hybrid+rerank | 0.736 [0.618, 0.854] | 0.544 [0.428, 0.660] | 0.503 [0.393, 0.613] | 0.552 [0.443, 0.659] | 2848 |
| default/hybrid | 0.697 [0.569, 0.815] | 0.482 [0.367, 0.596] | 0.464 [0.356, 0.571] | 0.520 [0.413, 0.625] | 39 |
