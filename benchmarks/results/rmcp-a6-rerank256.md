# rmcp-a6-rerank256

Data source: **synthetic**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| code-context/hybrid | 0.803 [0.758, 0.846] | 0.009 [0.008, 0.010] | 0.557 [0.509, 0.605] | 0.573 [0.528, 0.617] | 75 |
| code-context/hybrid+rerank | 0.794 [0.748, 0.837] | 0.009 [0.008, 0.009] | 0.541 [0.491, 0.591] | 0.559 [0.514, 0.605] | 753 |
