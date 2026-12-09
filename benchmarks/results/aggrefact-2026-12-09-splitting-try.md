# Splitting try on LLM-AggreFact dev

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a`. Rule: `docs/prereg/2026-12-09-error-profile.md` (the one try). No test read, no new run.

## Verdict

Not kept: the fix is not built. Average BAcc 68.20 before, 68.24 after; gain +0.04 (needed +0.5); worst subset +0.00 (allowed -2).

| subset | claims | claims changed | BAcc before | BAcc after |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 9 | 58.91 | 59.07 |
| AggreFact-XSum | 777 | 0 | 60.93 | 60.93 |
| ClaimVerify | 1000 | 1 | 77.64 | 77.70 |
| ExpertQA | 1000 | 0 | 54.82 | 54.82 |
| FactCheck-GPT | 1000 | 0 | 67.54 | 67.54 |
| Lfqa | 1000 | 0 | 80.20 | 80.20 |
| RAGTruth | 1000 | 1 | 67.06 | 67.11 |
| Reveal | 1000 | 0 | 83.27 | 83.27 |
| TofuEval-MediaS | 1000 | 2 | 64.22 | 64.34 |
| TofuEval-MeetB | 1000 | 0 | 68.40 | 68.40 |
| Wice | 349 | 0 | 67.23 | 67.23 |
