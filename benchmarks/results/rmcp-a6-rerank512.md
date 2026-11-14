# rmcp-a6-rerank512

Data source: **synthetic**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| code-context/hybrid | 0.803 [0.758, 0.846] | 0.009 [0.008, 0.010] | 0.557 [0.509, 0.605] | 0.573 [0.528, 0.617] | 15 |
| code-context/hybrid+rerank | 0.803 [0.758, 0.846] | 0.009 [0.008, 0.010] | 0.576 [0.525, 0.625] | 0.588 [0.541, 0.633] | 1597 |
