# o1-base-rmcp

M49 dev split, mock LLM with no token delay. Relevance gate off.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 147/199 | 26.1% | 40.8% | 47.6% | 0/0 | 0 | 19/1242 | 23/1245 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 121 | 55.4% | 0.971 | 0.417 | 0.421 |
| multi_part | 15 | 26.7% | 0.974 | 0.707 | 0.696 |
| pooled (comparison, other, procedural) | 11 | 54.5% | 0.971 | 0.425 | 0.429 |
| all | 147 | 52.4% | 0.971 | 0.448 | 0.449 |
