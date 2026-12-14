# Premise parity: `closest3-gated` in Python against the product, margin 0.35

9585 dev claims scored by both (0 with an error on one side are left out).

- Claims the two split into a different number of sentences: 0.
- Sentence scores within 0.005: 7699 of 10408; Python higher on 1480, lower on 1229.
- Claim decisions that differ: 393 (0 from the sentence split, 181 from a score, 212 from the verdict alone).
- Product reasons behind the verdict-only differences: {'number_mismatch': 92, 'entity_mismatch': 128}.
- BAcc on all dev: Python 68.15, product 66.85, difference 1.30 (95% 0.70 to 1.84).
- BAcc on dev-B: Python 67.26, product 65.39, difference 1.87 (95% 0.83 to 2.88).

| subset | claims | scores within / sentences | decisions differ | BAcc Python | BAcc product |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 807 / 1084 | 64 | 61.47 | 58.83 |
| AggreFact-XSum | 777 | 523 / 777 | 42 | 61.20 | 58.94 |
| ClaimVerify | 1000 | 783 / 1020 | 43 | 77.39 | 77.34 |
| ExpertQA | 1000 | 739 / 1042 | 21 | 53.38 | 53.61 |
| FactCheck-GPT | 1000 | 892 / 1028 | 20 | 64.72 | 63.17 |
| Lfqa | 1000 | 807 / 1013 | 23 | 78.90 | 77.97 |
| RAGTruth | 1000 | 655 / 1016 | 44 | 67.36 | 65.27 |
| Reveal | 1000 | 856 / 1013 | 36 | 84.63 | 81.94 |
| TofuEval-MediaS | 1000 | 731 / 1045 | 45 | 63.54 | 64.31 |
| TofuEval-MeetB | 1000 | 693 / 1003 | 40 | 69.13 | 68.72 |
| Wice | 349 | 213 / 367 | 15 | 67.89 | 65.25 |
