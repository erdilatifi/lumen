# m7-heldout

Held-out split, run once. M7 kept changes: whole code-line candidates, exact-quote verification (verbatim sentences and code lines skip NLI), rule-label and list-marker fixes, ies stemming, mdBook include directives excluded. Retrieval pipeline unchanged.

| Set | Answered | False abstains | Citing gold | Unanswerable answered | Broken | p50 ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 heldout | 53/53 | 0.0% | 43.4% | 3/5 | 0 | 1672 | 2353 |
| rust-synth-300 heldout | 53/56 | 5.4% | 41.5% | 16/18 | 0 | 1491 | 2327 |
| rmcp-synth-300 heldout | 88/117 | 24.8% | 37.5% | 9/16 | 0 | 603 | 1364 |
| out-of-scope | 0/0 | - | - | 5/45 | 0 | 27 | 1482 |
