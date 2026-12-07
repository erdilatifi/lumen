# o1-granite-rmcp

M49 dev split, mock LLM with no token delay. relevance_min 1.01: every supported claim scored, best score logged.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rmcp-synth-300 dev | 0/199 | 100.0% | - | - | 0/0 | 0 | 215/1510 | 220/1515 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| all | 0 | nan% | nan | nan | nan |
