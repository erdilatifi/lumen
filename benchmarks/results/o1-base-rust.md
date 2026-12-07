# o1-base-rust

M49 dev split, mock LLM with no token delay. Relevance gate off.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 23/23 | 0.0% | 56.5% | 46.2% | 3/5 | 0 | 28/266 | 33/271 |
| rust-synth-300 dev | 62/62 | 0.0% | 37.1% | 61.2% | 5/6 | 0 | 25/171 | 31/176 |
| out-of-scope | 0/0 | - | - | 100.0% | 7/45 | 0 | 21/371 | 21/373 |

Calibration per question class, dev tier

| Class | Answered | Correct | Mean confidence | ECE | Brier |
| --- | --- | --- | --- | --- | --- |
| factoid | 39 | 46.2% | 0.963 | 0.502 | 0.498 |
| other | 17 | 52.9% | 0.967 | 0.437 | 0.439 |
| procedural | 16 | 50.0% | 0.963 | 0.463 | 0.464 |
| pooled (comparison, multi_part) | 13 | 38.5% | 0.964 | 0.580 | 0.574 |
| all | 85 | 47.1% | 0.964 | 0.494 | 0.491 |
