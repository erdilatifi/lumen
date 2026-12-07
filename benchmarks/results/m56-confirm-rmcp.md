# m56-confirm-rmcp

M56 confirm tier, mock LLM, real relevance gate, default.yaml on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 confirm | 86/99 | 13.1% | 67.4% | 36.5% | 10/16 | 0 | 34/756 | 861/1481 |

Retrieval, hybrid, `default` index, same cases

| Set | Answerable | Recall@2k [95%] | Context precision [95%] | MRR [95%] | nDCG@10 [95%] |
| --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 confirm | 99 | 0.949 [0.899, 0.990] | 0.782 [0.719, 0.844] | 0.701 [0.632, 0.771] | 0.750 [0.691, 0.808] |
