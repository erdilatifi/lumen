# m7-codeline-dev

Dev split only. Whole code-line candidates in the extractive answer, exact-quote verification (verbatim sentences and code lines skip NLI), rule-label and list-marker fixes, ies stemming.

| Set | Answered | False abstains | Citing gold | Unanswerable answered | Broken | p50 ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| rust-synth-300 dev | 203/209 | 2.9% | 48.8% | 9/10 | 0 | 1500 | 2391 |
| rmcp-synth-300 dev | 117/149 | 21.5% | 53.0% | 10/12 | 0 | 773 | 1884 |
