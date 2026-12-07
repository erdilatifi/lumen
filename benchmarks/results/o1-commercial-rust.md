# o1-commercial-rust

M49 dev split, mock LLM with no token delay, real relevance gate. Pipeline commercial on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 23/23 | 0.0% | 47.8% | 47.8% | 0/5 | 0 | 113/286 | 119/292 |
| rust-synth-300 dev | 57/62 | 8.1% | 43.9% | 55.0% | 3/6 | 0 | 112/282 | 119/288 |
| out-of-scope | 0/0 | - | - | 100.0% | 1/45 | 0 | 18/390 | 18/396 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 36 | 47.2% | 0.978 | 0.505 | 0.504 |
| other | 17 | 58.8% | 0.978 | 0.389 | 0.394 |
| procedural | 16 | 50.0% | 0.977 | 0.477 | 0.478 |
| pooled (comparison, multi_part) | 11 | 36.4% | 0.978 | 0.615 | 0.609 |
| all | 80 | 48.8% | 0.978 | 0.490 | 0.490 |
