# m56-confirm-rust

M56 confirm tier, mock LLM, real relevance gate, default.yaml on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-synth-300 confirm | 79/89 | 11.2% | 45.6% | 57.0% | 7/8 | 0 | 44/636 | 1546/2355 |

Retrieval, hybrid, `default` index, same cases

| Set | Answerable | Recall@2k [95%] | Context precision [95%] | MRR [95%] | nDCG@10 [95%] |
| --- | --- | --- | --- | --- | --- |
| rust-synth-300 confirm | 89 | 0.901 [0.843, 0.951] | 0.733 [0.658, 0.806] | 0.629 [0.554, 0.708] | 0.672 [0.607, 0.738] |
