# Information audit on LLM-AggreFact dev

System `probe@47760a509a5a550230c445d2aa533b4d5d746234`, run 47964443501, commit 47760a509a5a550230c445d2aa533b4d5d746234. 9585 claims scored, 0 skipped.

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
| score | 0.722 | 0.709 to 0.735 | 0.1209 | 0.1066 to 0.1356 |  |  |  |
| claim_chars | 0.481 | 0.471 to 0.491 | 0.0034 | 0.0013 to 0.0061 | 0.0130 | 0.0066 to 0.0203 | yes |
| doc_chars | 0.511 | 0.503 to 0.519 | 0.0023 | 0.0001 to 0.0053 | 0.0112 | 0.0050 to 0.0185 | yes |
| evidence_best_min | 0.689 | 0.677 to 0.700 | 0.0995 | 0.0863 to 0.1132 | 0.0042 | 0.0009 to 0.0085 | no |
| evidence_count | 0.660 | 0.648 to 0.674 | 0.0785 | 0.0673 to 0.0905 | 0.0020 | -0.0004 to 0.0052 | no |
| evidence_mean | 0.684 | 0.672 to 0.696 | 0.0881 | 0.0765 to 0.1005 | 0.0035 | 0.0002 to 0.0078 | no |
| novel_mass | 0.286 | 0.275 to 0.297 | 0.1083 | 0.0965 to 0.1211 | 0.0446 | 0.0356 to 0.0556 | yes |
| novel_name | 0.458 | 0.451 to 0.465 | 0.0182 | 0.0130 to 0.0243 | 0.0107 | 0.0055 to 0.0172 | yes |
| novel_number | 0.439 | 0.432 to 0.447 | 0.0369 | 0.0297 to 0.0451 | 0.0187 | 0.0133 to 0.0243 | yes |
| sentences | 0.501 | 0.494 to 0.509 | 0.0000 | -0.0001 to 0.0007 | 0.0019 | -0.0011 to 0.0067 | no |

## The score by subset

| subset | claims | supported | AUROC | 95% CI | I(Y;S) bits | H(Y\|S) bits | Fano error % |
| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| AggreFact-CNN | 459 | 400 | 0.551 | 0.468 to 0.632 | 0.000 | 1.000 | 50.0 |
| AggreFact-XSum | 777 | 394 | 0.680 | 0.644 to 0.718 | 0.078 | 0.922 | 33.7 |
| ClaimVerify | 1000 | 752 | 0.824 | 0.796 to 0.849 | 0.289 | 0.711 | 19.5 |
| ExpertQA | 1000 | 807 | 0.541 | 0.491 to 0.584 | 0.002 | 0.998 | 47.5 |
| FactCheck-GPT | 1000 | 167 | 0.803 | 0.767 to 0.837 | 0.219 | 0.781 | 23.2 |
| Lfqa | 1000 | 575 | 0.857 | 0.833 to 0.880 | 0.360 | 0.640 | 16.2 |
| RAGTruth | 1000 | 906 | 0.709 | 0.658 to 0.753 | 0.167 | 0.833 | 26.4 |
| Reveal | 1000 | 233 | 0.913 | 0.889 to 0.933 | 0.480 | 0.520 | 11.7 |
| TofuEval-MediaS | 1000 | 811 | 0.648 | 0.603 to 0.692 | 0.049 | 0.951 | 37.0 |
| TofuEval-MeetB | 1000 | 816 | 0.682 | 0.640 to 0.722 | 0.088 | 0.912 | 32.7 |
| Wice | 349 | 115 | 0.716 | 0.657 to 0.775 | 0.135 | 0.865 | 28.7 |

## Likelihood ratio of the score, pooled

| score from | to | claims | LR(unsupported) |
| ---: | ---: | ---: | ---: |
| 0.0000 | 0.0000 | 255 | 1.25 |
| 0.0001 | 0.0021 | 734 | 4.77 |
| 0.0022 | 0.0064 | 933 | 2.64 |
| 0.0065 | 0.0162 | 954 | 1.98 |
| 0.0163 | 0.0374 | 958 | 1.70 |
| 0.0375 | 0.0908 | 960 | 1.32 |
| 0.0909 | 0.3354 | 957 | 0.99 |
| 0.3359 | 0.7912 | 958 | 0.68 |
| 0.7916 | 0.9587 | 959 | 0.45 |
| 0.9588 | 0.9884 | 966 | 0.32 |
| 0.9885 | 1.0000 | 951 | 0.15 |
