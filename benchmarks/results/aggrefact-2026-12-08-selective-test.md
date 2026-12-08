# Selective prediction on LLM-AggreFact test

Cut-offs fitted on dev: a side decides only if the one-sided 95% Wilson lower bound of its accuracy on dev is at least 0.95. Everything between the cut-offs is left undecided.

| system | supported at score | unsupported at score | claims | coverage % | 95% CI | accuracy on decided % | 95% CI |
| --- | ---: | ---: | ---: | ---: | --- | ---: | --- |
| lumen | 0.9914 | never | 8972 | 7.8 | 7.3 to 8.3 | 96.3 | 94.7 to 97.6 |

## lumen by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 558 | 19 | 3.4 | 89.5 |
| AggreFact-XSum | 558 | 5 | 0.9 | 100.0 |
| ClaimVerify | 1000 | 162 | 16.2 | 96.9 |
| ExpertQA | 1000 | 14 | 1.4 | 100.0 |
| FactCheck-GPT | 1000 | 16 | 1.6 | 81.2 |
| Lfqa | 1000 | 157 | 15.7 | 100.0 |
| RAGTruth | 1000 | 93 | 9.3 | 100.0 |
| Reveal | 1000 | 79 | 7.9 | 88.6 |
| TofuEval-MediaS | 726 | 59 | 8.1 | 96.6 |
| TofuEval-MeetB | 772 | 91 | 11.8 | 94.5 |
| Wice | 358 | 5 | 1.4 | 100.0 |
