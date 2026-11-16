# m8-heldout-noverify

Held-out split, verification off (bare pipeline: no claim check, no relevance gate), fresh server process so no generation or query-vector cache hits, rate limit raised to 100000/min. Same binary and config as m8-heldout. Citing gold needs verified claims, so it reads 0 here and the wrong-answer column misses gold-citation credit.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 heldout | 53/53 | 0.0% | 0.0% | 57.1% | 3/5 | 0 | 13/15 | 1645/2237 |
| rust-synth-300 heldout | 54/56 | 3.6% | 0.0% | 68.6% | 16/18 | 0 | 14/41 | 1352/2172 |
| rmcp-synth-300 heldout | 88/117 | 24.8% | 0.0% | 59.8% | 9/16 | 0 | 15/46 | 467/1259 |
| out-of-scope | 0/0 | - | - | 100.0% | 5/45 | 0 | 12/15 | 13/1473 |
