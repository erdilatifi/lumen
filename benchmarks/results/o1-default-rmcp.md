# o1-default-rmcp

M49 dev split, mock LLM with no token delay, real relevance gate. Pipeline default on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 131/199 | 34.2% | 49.6% | 41.2% | 0/0 | 0 | 28/853 | 32/856 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 110 | 60.0% | 0.971 | 0.371 | 0.378 |
| pooled (comparison, multi_part, other, procedural) | 21 | 52.4% | 0.971 | 0.447 | 0.451 |
| all | 131 | 58.8% | 0.971 | 0.383 | 0.390 |
