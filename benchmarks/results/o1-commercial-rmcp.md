# o1-commercial-rmcp

M49 dev split, mock LLM with no token delay, real relevance gate. Pipeline commercial on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 128/199 | 35.7% | 49.2% | 39.8% | 0/0 | 0 | 104/931 | 109/934 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 106 | 62.3% | 0.977 | 0.354 | 0.360 |
| pooled (comparison, multi_part, other, procedural) | 22 | 50.0% | 0.978 | 0.478 | 0.479 |
| all | 128 | 60.2% | 0.977 | 0.375 | 0.381 |
