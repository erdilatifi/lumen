# Information audit on LLM-AggreFact dev

System `lumen@47760a509a5a550230c445d2aa533b4d5d746234`, run 47952506041, commit 47760a509a5a550230c445d2aa533b4d5d746234. 9585 claims scored, 0 skipped.

Every figure weights the two classes equally inside each subset and the subsets equally, so H(Y) is 1 bit and the error is a balanced error. Information is a plug-in estimate on quantile bins with the Miller-Madow correction. Intervals use 1000 resamples stratified by subset and class (seed 0); information intervals are shifted by the bootstrap bias. A signal is admitted when the lower bound of the information it adds to the score is above 0.005 bits.

## The M57 score

| quantity | value |
| --- | ---: |
| H(Y \| S), pooled | 0.879 bits |
| H(Y \| S), mean of subsets | 0.832 bits |
| Fano bound on balanced error, pooled | at least 29.8% |
| H(Y \| S) allowed at 95% | 0.286 bits |
| gap to close | 0.593 bits |

The bound holds for rules that read the score through its 10 quantile bins.

## Signals, pooled

claim_chars and doc_chars are covariates, not evidence about support. Where one passes the gate it says that how the score reads varies with length.

| signal | AUROC | 95% CI | I(Y;S) bits | 95% CI | added bits | 95% CI | admitted |
| --- | ---: | --- | ---: | --- | ---: | --- | --- |
| score | 0.721 | 0.709 to 0.734 | 0.1207 | 0.1062 to 0.1357 |  |  |  |
| claim_chars | 0.481 | 0.471 to 0.491 | 0.0034 | 0.0013 to 0.0061 | 0.0123 | 0.0064 to 0.0191 | yes |
| doc_chars | 0.511 | 0.503 to 0.519 | 0.0023 | 0.0001 to 0.0053 | 0.0110 | 0.0050 to 0.0184 | yes |
| evidence_best_min | 0.690 | 0.678 to 0.701 | 0.1003 | 0.0872 to 0.1143 | 0.0047 | 0.0013 to 0.0091 | no |
| evidence_count | 0.660 | 0.647 to 0.673 | 0.0783 | 0.0670 to 0.0906 | 0.0021 | -0.0003 to 0.0054 | no |
| evidence_mean | 0.685 | 0.674 to 0.697 | 0.0893 | 0.0778 to 0.1024 | 0.0036 | 0.0003 to 0.0080 | no |
| sentences | 0.501 | 0.494 to 0.509 | 0.0000 | -0.0001 to 0.0007 | 0.0020 | -0.0011 to 0.0069 | no |

## The score by subset

| subset | claims | supported | AUROC | 95% CI | I(Y;S) bits | H(Y\|S) bits | Fano error % |
| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 400 | 0.551 | 0.470 to 0.631 | 0.000 | 1.000 | 50.0 |
| AggreFact-XSum | 777 | 394 | 0.679 | 0.642 to 0.717 | 0.079 | 0.921 | 33.6 |
| ClaimVerify | 1000 | 752 | 0.823 | 0.796 to 0.849 | 0.288 | 0.712 | 19.5 |
| ExpertQA | 1000 | 807 | 0.541 | 0.491 to 0.584 | 0.002 | 0.998 | 47.5 |
| FactCheck-GPT | 1000 | 167 | 0.803 | 0.767 to 0.837 | 0.215 | 0.785 | 23.4 |
| Lfqa | 1000 | 575 | 0.856 | 0.832 to 0.879 | 0.358 | 0.642 | 16.3 |
| RAGTruth | 1000 | 906 | 0.708 | 0.658 to 0.751 | 0.163 | 0.837 | 26.7 |
| Reveal | 1000 | 233 | 0.913 | 0.889 to 0.933 | 0.479 | 0.521 | 11.7 |
| TofuEval-MediaS | 1000 | 811 | 0.647 | 0.601 to 0.690 | 0.045 | 0.955 | 37.6 |
| TofuEval-MeetB | 1000 | 816 | 0.682 | 0.641 to 0.722 | 0.083 | 0.917 | 33.2 |
| Wice | 349 | 115 | 0.716 | 0.657 to 0.775 | 0.135 | 0.865 | 28.7 |

## Likelihood ratio of the score, pooled

| score from | to | claims | LR(unsupported) |
| ---: | ---: | ---: | ---: |
| 0.0000 | 0.0000 | 255 | 1.25 |
| 0.0001 | 0.0021 | 737 | 4.86 |
| 0.0022 | 0.0065 | 947 | 2.67 |
| 0.0066 | 0.0161 | 938 | 1.86 |
| 0.0162 | 0.0376 | 959 | 1.71 |
| 0.0378 | 0.0920 | 957 | 1.36 |
| 0.0921 | 0.3353 | 958 | 0.99 |
| 0.3354 | 0.7932 | 959 | 0.68 |
| 0.7935 | 0.9583 | 958 | 0.47 |
| 0.9585 | 0.9884 | 963 | 0.30 |
| 0.9885 | 1.0000 | 954 | 0.15 |
