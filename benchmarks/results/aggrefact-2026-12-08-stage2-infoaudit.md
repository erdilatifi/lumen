# Information audit on LLM-AggreFact dev

System `probe@47760a509a5a550230c445d2aa533b4d5d746234`, run 47967179576, commit 47760a509a5a550230c445d2aa533b4d5d746234. 9585 claims scored, 0 skipped.

Every figure weights the two classes equally inside each subset and the subsets equally, so H(Y) is 1 bit and the error is a balanced error. Information is a plug-in estimate on quantile bins with the Miller-Madow correction. Intervals use 1000 resamples stratified by subset and class (seed 0); information intervals are shifted by the bootstrap bias. A signal is admitted when the lower bound of the information it adds to the score is above 0.005 bits.

## The M57 score

| quantity | value |
| --- | ---: |
| H(Y \| S), pooled | 0.879 bits |
| H(Y \| S), mean of subsets | 0.830 bits |
| Fano bound on balanced error, pooled | at least 29.8% |
| H(Y \| S) allowed at 95% | 0.286 bits |
| gap to close | 0.593 bits |

The bound holds for rules that read the score through its 10 quantile bins.

## Signals, pooled

claim_chars and doc_chars are covariates, not evidence about support. Where one passes the gate it says that how the score reads varies with length.

| signal | AUROC | 95% CI | I(Y;S) bits | 95% CI | added bits | 95% CI | admitted |
| --- | ---: | --- | ---: | --- | ---: | --- | --- |
| score | 0.722 | 0.709 to 0.735 | 0.1209 | 0.1066 to 0.1358 |  |  |  |
| claim_chars | 0.481 | 0.471 to 0.491 | 0.0034 | 0.0013 to 0.0061 | 0.0130 | 0.0067 to 0.0205 | yes |
| cover_score | 0.744 | 0.731 to 0.757 | 0.1409 | 0.1257 to 0.1564 | 0.0325 | 0.0251 to 0.0409 | yes |
| cover_supported | 0.671 | 0.660 to 0.681 | 0.1002 | 0.0867 to 0.1138 | 0.0190 | 0.0130 to 0.0253 | yes |
| doc_chars | 0.511 | 0.503 to 0.519 | 0.0023 | 0.0001 to 0.0053 | 0.0113 | 0.0051 to 0.0186 | yes |
| evidence_best_min | 0.689 | 0.678 to 0.701 | 0.1002 | 0.0869 to 0.1139 | 0.0061 | 0.0020 to 0.0119 | no |
| evidence_count | 0.660 | 0.647 to 0.674 | 0.0787 | 0.0674 to 0.0909 | 0.0022 | -0.0004 to 0.0056 | no |
| evidence_mean | 0.684 | 0.673 to 0.696 | 0.0886 | 0.0770 to 0.1011 | 0.0043 | 0.0008 to 0.0092 | no |
| novel_mass | 0.286 | 0.275 to 0.297 | 0.1083 | 0.0965 to 0.1211 | 0.0448 | 0.0361 to 0.0559 | yes |
| novel_name | 0.458 | 0.451 to 0.465 | 0.0182 | 0.0130 to 0.0243 | 0.0107 | 0.0054 to 0.0170 | yes |
| novel_number | 0.439 | 0.432 to 0.447 | 0.0369 | 0.0297 to 0.0451 | 0.0188 | 0.0135 to 0.0243 | yes |
| sentences | 0.501 | 0.494 to 0.509 | 0.0000 | -0.0001 to 0.0007 | 0.0019 | -0.0011 to 0.0068 | no |

## The score by subset

| subset | claims | supported | AUROC | 95% CI | I(Y;S) bits | H(Y\|S) bits | Fano error % |
| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 400 | 0.551 | 0.469 to 0.631 | 0.006 | 0.994 | 45.3 |
| AggreFact-XSum | 777 | 394 | 0.679 | 0.642 to 0.717 | 0.079 | 0.921 | 33.6 |
| ClaimVerify | 1000 | 752 | 0.824 | 0.797 to 0.849 | 0.287 | 0.713 | 19.6 |
| ExpertQA | 1000 | 807 | 0.541 | 0.491 to 0.584 | 0.002 | 0.998 | 47.5 |
| FactCheck-GPT | 1000 | 167 | 0.803 | 0.767 to 0.838 | 0.215 | 0.785 | 23.4 |
| Lfqa | 1000 | 575 | 0.857 | 0.833 to 0.880 | 0.360 | 0.640 | 16.2 |
| RAGTruth | 1000 | 906 | 0.710 | 0.660 to 0.755 | 0.165 | 0.835 | 26.5 |
| Reveal | 1000 | 233 | 0.913 | 0.889 to 0.933 | 0.480 | 0.520 | 11.7 |
| TofuEval-MediaS | 1000 | 811 | 0.648 | 0.602 to 0.691 | 0.048 | 0.952 | 37.1 |
| TofuEval-MeetB | 1000 | 816 | 0.682 | 0.640 to 0.722 | 0.085 | 0.915 | 33.0 |
| Wice | 349 | 115 | 0.720 | 0.661 to 0.779 | 0.139 | 0.861 | 28.4 |

## Likelihood ratio of the score, pooled

| score from | to | claims | LR(unsupported) |
| ---: | ---: | ---: | ---: |
| 0.0000 | 0.0000 | 255 | 1.25 |
| 0.0001 | 0.0021 | 730 | 4.81 |
| 0.0022 | 0.0064 | 934 | 2.67 |
| 0.0065 | 0.0162 | 958 | 1.98 |
| 0.0163 | 0.0373 | 958 | 1.63 |
| 0.0374 | 0.0908 | 958 | 1.39 |
| 0.0909 | 0.3366 | 958 | 0.95 |
| 0.3368 | 0.7911 | 958 | 0.69 |
| 0.7912 | 0.9587 | 959 | 0.45 |
| 0.9588 | 0.9884 | 963 | 0.32 |
| 0.9885 | 1.0000 | 954 | 0.15 |
