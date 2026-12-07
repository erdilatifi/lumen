# m56-dryrun-rust

M56 dev tier, mock LLM, real relevance gate, default.yaml on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-synth-300 dev | 57/62 | 8.1% | 43.9% | 55.0% | 3/6 | 0 | 21/155 | 1406/2360 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 28 | 42.9% | 0.978 | 0.549 | 0.546 |
| other | 16 | 62.5% | 0.978 | 0.353 | 0.359 |
| pooled (comparison, multi_part, procedural) | 13 | 38.5% | 0.978 | 0.594 | 0.589 |
| all | 57 | 47.4% | 0.978 | 0.504 | 0.503 |

Retrieval, hybrid, `default` index, same cases

| Set | Answerable | Recall@2k [95%] | Context precision [95%] | MRR [95%] | nDCG@10 [95%] |
| --- | --- | --- | --- | --- | --- |
| rust-synth-300 dev | 62 | 0.908 [0.834, 0.968] | 0.783 [0.698, 0.864] | 0.725 [0.636, 0.810] | 0.739 [0.659, 0.814] |
