# P-B7: combiner refit, `lumen@claude/ship-combiner-2side-a02429`, margin 0.35

Stop: the weights are not committed.

- Leave one subset out over 9585 dev claims: 66.85 to 67.07, gain 0.22 (needs 0.50).
- Worst subset -1.25 (allowed -2.00).
- Floors: swaps None/106 (not measured); human None/100 (not measured); ragtruth risk None (not measured).

| subset | claims | BAcc product | BAcc combined |
| --- | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 58.83 | 61.23 |
| AggreFact-XSum | 777 | 58.94 | 58.94 |
| ClaimVerify | 1000 | 77.34 | 77.74 |
| ExpertQA | 1000 | 53.61 | 53.61 |
| FactCheck-GPT | 1000 | 63.17 | 63.17 |
| Lfqa | 1000 | 77.97 | 78.06 |
| RAGTruth | 1000 | 65.27 | 65.49 |
| Reveal | 1000 | 81.94 | 81.81 |
| TofuEval-MediaS | 1000 | 64.31 | 63.06 |
| TofuEval-MeetB | 1000 | 68.72 | 69.02 |
| Wice | 349 | 65.25 | 65.69 |
