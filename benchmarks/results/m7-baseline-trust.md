# m7-baseline-trust

Baseline before M7 changes. Release build at 5a844cc, mock extractive generator, NLI verifier on, default pipeline. One run.

| Set | Answered | False abstains | Citing gold | Unanswerable answered | Broken | p50 ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rust-learner-60 dev | 0/0 | - | - | 1/2 | 0 | 806 | 1508 |
| rust-learner-60 heldout | 53/53 | 0.0% | 43.4% | 3/5 | 0 | 1939 | 2669 |
| rust-synth-300 dev | 189/209 | 9.6% | 32.8% | 8/10 | 0 | 1547 | 2504 |
| rust-synth-300 heldout | 51/56 | 8.9% | 35.3% | 16/18 | 0 | 1613 | 2609 |
| rmcp-synth-300 dev | 107/149 | 28.2% | 48.6% | 10/12 | 0 | 740 | 1680 |
| rmcp-synth-300 heldout | 81/117 | 30.8% | 39.5% | 9/16 | 0 | 629 | 1587 |
| out-of-scope | 0/0 | - | - | 4/45 | 0 | 23 | 1310 |
