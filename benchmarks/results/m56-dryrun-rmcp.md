# m56-dryrun-rmcp

M56 dev tier, mock LLM, real relevance gate, default.yaml on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 128/199 | 35.7% | 49.2% | 39.8% | 0/0 | 0 | 68/1050 | 796/1813 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 106 | 62.3% | 0.977 | 0.354 | 0.360 |
| pooled (comparison, multi_part, other, procedural) | 22 | 50.0% | 0.978 | 0.478 | 0.479 |
| all | 128 | 60.2% | 0.977 | 0.375 | 0.381 |

Retrieval, hybrid, `default` index, same cases

| Set | Answerable | Recall@2k [95%] | Context precision [95%] | MRR [95%] | nDCG@10 [95%] |
| --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 199 | 0.785 [0.733, 0.835] | 0.607 [0.552, 0.661] | 0.589 [0.534, 0.645] | 0.591 [0.542, 0.641] |
