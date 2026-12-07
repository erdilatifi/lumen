# o1-default-rust

M49 dev split, mock LLM with no token delay, real relevance gate. Pipeline default on its own index.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 23/23 | 0.0% | 52.2% | 43.5% | 0/5 | 0 | 32/355 | 37/360 |
| rust-synth-300 dev | 58/62 | 6.5% | 41.4% | 55.6% | 5/6 | 0 | 25/163 | 29/167 |
| out-of-scope | 0/0 | - | - | 100.0% | 2/45 | 0 | 14/386 | 14/389 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 36 | 52.8% | 0.973 | 0.445 | 0.445 |
| other | 17 | 58.8% | 0.974 | 0.385 | 0.391 |
| procedural | 16 | 43.8% | 0.971 | 0.534 | 0.530 |
| pooled (comparison, multi_part) | 12 | 41.7% | 0.973 | 0.556 | 0.553 |
| all | 81 | 50.6% | 0.973 | 0.467 | 0.466 |
