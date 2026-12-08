# Information audit on LLM-AggreFact dev

System `probe@47760a509a5a550230c445d2aa533b4d5d746234`, run 47970722431, commit 47760a509a5a550230c445d2aa533b4d5d746234. 9585 claims scored, 0 skipped.

Every figure weights the two classes equally inside each subset and the subsets equally, so H(Y) is 1 bit and the error is a balanced error. Information is a plug-in estimate on quantile bins with the Miller-Madow correction. Intervals use 1000 resamples stratified by subset and class (seed 0); information intervals are shifted by the bootstrap bias. A signal is admitted when the lower bound of the information it adds to the score is above 0.005 bits.

## The M57 score

| quantity | value |
| --- | ---: |
| H(Y \| S), pooled | 0.879 bits |
| H(Y \| S), mean of subsets | 0.829 bits |
| Fano bound on balanced error, pooled | at least 29.8% |
| H(Y \| S) allowed at 95% | 0.286 bits |
| gap to close | 0.593 bits |

The bound holds for rules that read the score through its 10 quantile bins.

## Signals, pooled

claim_chars and doc_chars are covariates, not evidence about support. Where one passes the gate it says that how the score reads varies with length.

| signal | AUROC | 95% CI | I(Y;S) bits | 95% CI | added bits | 95% CI | admitted |
| --- | ---: | --- | ---: | --- | ---: | --- | --- |
| score | 0.722 | 0.709 to 0.735 | 0.1206 | 0.1062 to 0.1356 |  |  |  |
| claim_chars | 0.481 | 0.471 to 0.491 | 0.0034 | 0.0013 to 0.0061 | 0.0131 | 0.0068 to 0.0205 | yes |
| cover_score | 0.744 | 0.731 to 0.757 | 0.1399 | 0.1247 to 0.1550 | 0.0314 | 0.0240 to 0.0394 | yes |
| cover_supported | 0.670 | 0.659 to 0.680 | 0.0995 | 0.0862 to 0.1129 | 0.0184 | 0.0126 to 0.0248 | yes |
| doc_chars | 0.511 | 0.503 to 0.519 | 0.0023 | 0.0001 to 0.0053 | 0.0114 | 0.0053 to 0.0188 | yes |
| evidence_best_min | 0.689 | 0.677 to 0.701 | 0.0996 | 0.0867 to 0.1134 | 0.0052 | 0.0014 to 0.0103 | no |
| evidence_count | 0.660 | 0.647 to 0.673 | 0.0780 | 0.0667 to 0.0904 | 0.0021 | -0.0005 to 0.0053 | no |
| evidence_mean | 0.684 | 0.673 to 0.696 | 0.0883 | 0.0765 to 0.1011 | 0.0045 | 0.0010 to 0.0092 | no |
| gated_calls | 0.424 | 0.413 to 0.434 | 0.0269 | 0.0198 to 0.0350 | 0.0096 | 0.0050 to 0.0152 | no |
| gated_score | 0.738 | 0.725 to 0.750 | 0.1400 | 0.1250 to 0.1556 | 0.0245 | 0.0178 to 0.0316 | yes |
| gated_supported | 0.682 | 0.671 to 0.693 | 0.1084 | 0.0949 to 0.1214 | 0.0190 | 0.0127 to 0.0257 | yes |
| novel_mass | 0.286 | 0.275 to 0.297 | 0.1083 | 0.0965 to 0.1211 | 0.0448 | 0.0358 to 0.0555 | yes |
| novel_name | 0.458 | 0.451 to 0.465 | 0.0182 | 0.0130 to 0.0243 | 0.0107 | 0.0055 to 0.0171 | yes |
| novel_number | 0.439 | 0.432 to 0.447 | 0.0369 | 0.0297 to 0.0451 | 0.0187 | 0.0135 to 0.0243 | yes |
| sentences | 0.501 | 0.494 to 0.509 | 0.0000 | -0.0001 to 0.0007 | 0.0020 | -0.0011 to 0.0070 | no |

## The score by subset

| subset | claims | supported | AUROC | 95% CI | I(Y;S) bits | H(Y\|S) bits | Fano error % |
| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 400 | 0.551 | 0.469 to 0.632 | 0.000 | 1.000 | 50.0 |
| AggreFact-XSum | 777 | 394 | 0.679 | 0.643 to 0.717 | 0.077 | 0.923 | 33.8 |
| ClaimVerify | 1000 | 752 | 0.824 | 0.796 to 0.849 | 0.288 | 0.712 | 19.5 |
| ExpertQA | 1000 | 807 | 0.541 | 0.491 to 0.585 | 0.001 | 0.999 | 48.1 |
| FactCheck-GPT | 1000 | 167 | 0.804 | 0.767 to 0.838 | 0.222 | 0.778 | 23.0 |
| Lfqa | 1000 | 575 | 0.858 | 0.834 to 0.881 | 0.361 | 0.639 | 16.2 |
| RAGTruth | 1000 | 906 | 0.709 | 0.659 to 0.753 | 0.166 | 0.834 | 26.5 |
| Reveal | 1000 | 233 | 0.913 | 0.889 to 0.933 | 0.481 | 0.519 | 11.6 |
| TofuEval-MediaS | 1000 | 811 | 0.647 | 0.601 to 0.690 | 0.045 | 0.955 | 37.6 |
| TofuEval-MeetB | 1000 | 816 | 0.682 | 0.641 to 0.721 | 0.085 | 0.915 | 33.0 |
| Wice | 349 | 115 | 0.720 | 0.661 to 0.777 | 0.153 | 0.847 | 27.4 |

## Likelihood ratio of the score, pooled

| score from | to | claims | LR(unsupported) |
| ---: | ---: | ---: | ---: |
| 0.0000 | 0.0000 | 255 | 1.25 |
| 0.0001 | 0.0021 | 734 | 4.58 |
| 0.0022 | 0.0065 | 954 | 2.66 |
| 0.0066 | 0.0161 | 933 | 1.96 |
| 0.0162 | 0.0375 | 958 | 1.73 |
| 0.0376 | 0.0897 | 959 | 1.36 |
| 0.0901 | 0.3381 | 958 | 0.94 |
| 0.3388 | 0.7907 | 958 | 0.70 |
| 0.7911 | 0.9592 | 959 | 0.45 |
| 0.9594 | 0.9884 | 965 | 0.31 |
| 0.9885 | 1.0000 | 952 | 0.15 |
