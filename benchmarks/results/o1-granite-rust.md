# o1-granite-rust

M49 dev split, mock LLM with no token delay. relevance_min 1.01: every supported claim scored, best score logged.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 0/23 | 100.0% | - | - | 0/5 | 0 | 236/481 | 241/487 |
| rust-synth-300 dev | 0/62 | 100.0% | - | - | 0/6 | 0 | 232/401 | 236/406 |
| out-of-scope | 0/0 | - | - | - | 0/45 | 0 | 20/417 | 20/420 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| all | 0 | nan% | nan | nan | nan |
