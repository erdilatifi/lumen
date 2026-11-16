# m8-heldout

Held-out split, second read (first was m7-heldout). Relevance gate at relevance_min 0.05 chosen on dev only; embed batcher skips its window for a lone query; mock delay 15 ms per word.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 heldout | 53/53 | 0.0% | 43.4% | 55.6% | 1/5 | 0 | 15/109 | 1681/2432 |
| rust-synth-300 heldout | 47/56 | 16.1% | 42.6% | 67.7% | 15/18 | 0 | 16/121 | 1358/2314 |
| rmcp-synth-300 heldout | 73/117 | 37.6% | 41.1% | 52.5% | 7/16 | 0 | 23/154 | 497/1431 |
| out-of-scope | 0/0 | - | - | 100.0% | 2/45 | 0 | 13/71 | 13/1630 |
