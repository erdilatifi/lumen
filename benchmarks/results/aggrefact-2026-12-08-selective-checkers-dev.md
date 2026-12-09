# Selective prediction on LLM-AggreFact dev

Cut-offs fitted on dev: a side decides only if the one-sided 95% Wilson lower bound of its accuracy on dev is at least 0.95. Everything between the cut-offs is left undecided.

| system | supported at score | unsupported at score | claims | coverage % | 95% CI | accuracy on decided % | 95% CI |
| --- | ---: | ---: | ---: | ---: | --- | ---: | --- |
| lumen@6c78c955ed7f70678188f3690802eac6172614c7 | 0.9914 | never | 9585 | 7.4 | 6.9 to 8.0 | 96.5 | 95.2 to 97.8 |
| lumen@6c78c955ed7f70678188f3690802eac6172614c7+minicheck-roberta-large | 0.9872 | never | 9585 | 4.0 | 3.6 to 4.4 | 97.1 | 95.4 to 98.7 |
| lumen@6c78c955ed7f70678188f3690802eac6172614c7+hhem-2.1-open | 0.9803 | never | 9585 | 5.6 | 5.1 to 6.0 | 96.6 | 95.0 to 98.1 |
| lumen@6c78c955ed7f70678188f3690802eac6172614c7+factcg-deberta-v3-large | 0.9698 | never | 9585 | 2.0 | 1.7 to 2.3 | 97.9 | 95.7 to 99.5 |

## lumen@6c78c955ed7f70678188f3690802eac6172614c7 by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 24 | 5.2 | 87.5 |
| AggreFact-XSum | 777 | 4 | 0.5 | 75.0 |
| ClaimVerify | 1000 | 182 | 18.2 | 98.9 |
| ExpertQA | 1000 | 19 | 1.9 | 89.5 |
| FactCheck-GPT | 1000 | 11 | 1.1 | 81.8 |
| Lfqa | 1000 | 158 | 15.8 | 100.0 |
| RAGTruth | 1000 | 86 | 8.6 | 100.0 |
| Reveal | 1000 | 67 | 6.7 | 88.1 |
| TofuEval-MediaS | 1000 | 74 | 7.4 | 94.6 |
| TofuEval-MeetB | 1000 | 84 | 8.4 | 96.4 |
| Wice | 349 | 5 | 1.4 | 100.0 |

## lumen@6c78c955ed7f70678188f3690802eac6172614c7+minicheck-roberta-large by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 1 | 0.2 | 100.0 |
| AggreFact-XSum | 777 | 2 | 0.3 | 100.0 |
| ClaimVerify | 1000 | 77 | 7.7 | 98.7 |
| ExpertQA | 1000 | 3 | 0.3 | 100.0 |
| FactCheck-GPT | 1000 | 5 | 0.5 | 100.0 |
| Lfqa | 1000 | 99 | 9.9 | 100.0 |
| RAGTruth | 1000 | 33 | 3.3 | 100.0 |
| Reveal | 1000 | 73 | 7.3 | 91.8 |
| TofuEval-MediaS | 1000 | 48 | 4.8 | 95.8 |
| TofuEval-MeetB | 1000 | 40 | 4.0 | 95.0 |
| Wice | 349 | 2 | 0.6 | 100.0 |

## lumen@6c78c955ed7f70678188f3690802eac6172614c7+hhem-2.1-open by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 13 | 2.8 | 100.0 |
| AggreFact-XSum | 777 | 2 | 0.3 | 100.0 |
| ClaimVerify | 1000 | 109 | 10.9 | 97.2 |
| ExpertQA | 1000 | 24 | 2.4 | 83.3 |
| FactCheck-GPT | 1000 | 8 | 0.8 | 87.5 |
| Lfqa | 1000 | 118 | 11.8 | 100.0 |
| RAGTruth | 1000 | 52 | 5.2 | 100.0 |
| Reveal | 1000 | 22 | 2.2 | 86.4 |
| TofuEval-MediaS | 1000 | 86 | 8.6 | 94.2 |
| TofuEval-MeetB | 1000 | 96 | 9.6 | 97.9 |
| Wice | 349 | 3 | 0.9 | 100.0 |

## lumen@6c78c955ed7f70678188f3690802eac6172614c7+factcg-deberta-v3-large by subset

| subset | claims | decided | coverage % | accuracy on decided % |
| --- | ---: | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 1 | 0.2 | 100.0 |
| AggreFact-XSum | 777 | 1 | 0.1 | 100.0 |
| ClaimVerify | 1000 | 64 | 6.4 | 96.9 |
| ExpertQA | 1000 | 14 | 1.4 | 92.9 |
| FactCheck-GPT | 1000 | 0 | 0.0 |  |
| Lfqa | 1000 | 92 | 9.2 | 100.0 |
| RAGTruth | 1000 | 16 | 1.6 | 100.0 |
| Reveal | 1000 | 0 | 0.0 |  |
| TofuEval-MediaS | 1000 | 1 | 0.1 | 100.0 |
| TofuEval-MeetB | 1000 | 0 | 0.0 |  |
| Wice | 349 | 2 | 0.6 | 50.0 |
