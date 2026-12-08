# Selective prediction on LLM-AggreFact dev

Cut-offs fitted on dev: a side decides only if the one-sided 95% Wilson lower bound of its accuracy on dev is at least 0.95. Everything between the cut-offs is left undecided.

| system | supported at score | unsupported at score | claims | coverage % | 95% CI | accuracy on decided % | 95% CI |
| --- | ---: | ---: | ---: | ---: | --- | ---: | --- |
| lumen@8e893b2e3528fd5a8872b52b26917d3ec39b27ed | 0.9914 | never | 9585 | 7.5 | 6.9 to 8.0 | 96.5 | 95.2 to 97.8 |
| lumen@abl-base | 0.9982 | never | 9585 | 4.0 | 3.7 to 4.4 | 97.7 | 95.9 to 99.0 |
| lumen@abl-large | 0.9984 | never | 9585 | 3.7 | 3.3 to 4.1 | 97.2 | 95.4 to 98.8 |

## lumen@8e893b2e3528fd5a8872b52b26917d3ec39b27ed by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 24 | 5.2 | 87.5 |
| AggreFact-XSum | 777 | 4 | 0.5 | 75.0 |
| ClaimVerify | 1000 | 182 | 18.2 | 98.9 |
| ExpertQA | 1000 | 19 | 1.9 | 89.5 |
| FactCheck-GPT | 1000 | 11 | 1.1 | 81.8 |
| Lfqa | 1000 | 158 | 15.8 | 100.0 |
| RAGTruth | 1000 | 87 | 8.7 | 100.0 |
| Reveal | 1000 | 67 | 6.7 | 88.1 |
| TofuEval-MediaS | 1000 | 74 | 7.4 | 94.6 |
| TofuEval-MeetB | 1000 | 85 | 8.5 | 96.5 |
| Wice | 349 | 5 | 1.4 | 100.0 |

## lumen@abl-base by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 9 | 2.0 | 88.9 |
| AggreFact-XSum | 777 | 3 | 0.4 | 100.0 |
| ClaimVerify | 1000 | 92 | 9.2 | 98.9 |
| ExpertQA | 1000 | 20 | 2.0 | 90.0 |
| FactCheck-GPT | 1000 | 0 | 0.0 |  |
| Lfqa | 1000 | 122 | 12.2 | 100.0 |
| RAGTruth | 1000 | 54 | 5.4 | 100.0 |
| Reveal | 1000 | 2 | 0.2 | 100.0 |
| TofuEval-MediaS | 1000 | 37 | 3.7 | 91.9 |
| TofuEval-MeetB | 1000 | 46 | 4.6 | 95.7 |
| Wice | 349 | 2 | 0.6 | 100.0 |

## lumen@abl-large by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 1 | 0.2 | 100.0 |
| AggreFact-XSum | 777 | 2 | 0.3 | 100.0 |
| ClaimVerify | 1000 | 95 | 9.5 | 98.9 |
| ExpertQA | 1000 | 17 | 1.7 | 88.2 |
| FactCheck-GPT | 1000 | 1 | 0.1 | 0.0 |
| Lfqa | 1000 | 120 | 12.0 | 100.0 |
| RAGTruth | 1000 | 49 | 4.9 | 100.0 |
| Reveal | 1000 | 7 | 0.7 | 85.7 |
| TofuEval-MediaS | 1000 | 35 | 3.5 | 91.4 |
| TofuEval-MeetB | 1000 | 26 | 2.6 | 92.3 |
| Wice | 349 | 2 | 0.6 | 100.0 |
