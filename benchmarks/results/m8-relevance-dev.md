# m8-relevance-dev

Dev split. Relevance logged (relevance_min 0.0, gate never fires); embed batcher skips its window for a lone query; mock delay 15 ms per word.

| Set | Answered | False abstains | Citing gold | Wrong answers | Unanswerable answered | Broken | Engine p50/p95 ms | Total p50/p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 0/0 | - | - | 100.0% | 1/2 | 0 | 22/23 | 752/1410 |
| rust-synth-300 dev | 203/209 | 2.9% | 48.8% | 50.0% | 9/10 | 0 | 25/123 | 1512/2302 |
| rmcp-synth-300 dev | 116/149 | 22.1% | 53.4% | 45.2% | 10/12 | 0 | 24/255 | 594/1392 |
| out-of-scope | 0/0 | - | - | 100.0% | 5/45 | 0 | 14/82 | 14/1391 |
