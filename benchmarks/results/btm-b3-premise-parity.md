# Premise parity: `closest3-gated` in Python against the product, margin 0.35

9585 dev claims scored by both (0 with an error on one side are left out).

- Claims the two split into a different number of sentences: 0.
- Sentence scores within 0.005: 7716 of 10408; Python higher on 1478, lower on 1214.
- Claim decisions that differ: 73 (0 from the sentence split, 72 from a score, 1 from the verdict alone).
- Product reasons behind the verdict-only differences: {}.
- BAcc on all dev: Python 66.99, product 66.85, difference 0.14 (95% -0.03 to 0.33).
- BAcc on dev-B: Python 65.44, product 65.39, difference 0.05 (95% -0.26 to 0.39).

| subset | claims | scores within / sentences | decisions differ | BAcc Python | BAcc product |
| --- | ---: | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 803 / 1084 | 7 | 59.21 | 58.83 |
| AggreFact-XSum | 777 | 523 / 777 | 7 | 59.07 | 58.94 |
| ClaimVerify | 1000 | 782 / 1020 | 8 | 77.34 | 77.34 |
| ExpertQA | 1000 | 753 / 1042 | 5 | 53.43 | 53.61 |
| FactCheck-GPT | 1000 | 885 / 1028 | 6 | 63.77 | 63.17 |
| Lfqa | 1000 | 808 / 1013 | 9 | 77.71 | 77.97 |
| RAGTruth | 1000 | 653 / 1016 | 8 | 65.27 | 65.27 |
| Reveal | 1000 | 857 / 1013 | 2 | 82.37 | 81.94 |
| TofuEval-MediaS | 1000 | 729 / 1045 | 9 | 64.25 | 64.31 |
| TofuEval-MeetB | 1000 | 700 / 1003 | 10 | 68.59 | 68.72 |
| Wice | 349 | 223 / 367 | 2 | 65.90 | 65.25 |
