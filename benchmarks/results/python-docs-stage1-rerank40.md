# python-docs-stage1-rerank40

Data source: **llm-written**. Intervals are bootstrap 95%.

| Config | Recall@2k | Context precision | MRR | nDCG@10 | p95 ms |
| --- | --- | --- | --- | --- | --- |
| default/probe-rerank40 | 0.854 [0.756, 0.941] | 0.587 [0.479, 0.695] | 0.554 [0.444, 0.664] | 0.623 [0.522, 0.722] | 2153 |
| default/hybrid | 0.697 [0.569, 0.815] | 0.482 [0.367, 0.596] | 0.464 [0.356, 0.571] | 0.520 [0.413, 0.625] | 28 |
