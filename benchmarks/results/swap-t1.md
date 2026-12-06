# swap-t1

Test half of `claims-swaps-v2.jsonl`, 524 items, verifier `nli-deberta-v3-xsmall`. Label type: constructed. Rates in percent with 95% document-bootstrap intervals (2000 resamples, seed 7).

r* = 0.219551, fixed on the dev pool before this table was computed.

| Construction | n | (a) legacy | (b) typed guards | (c1) + flag | (c2) + R > r* |
| --- | --- | --- | --- | --- | --- |
| number-near (catch) | 22 | 63.6 [40.9, 84.0] | 72.7 [52.2, 91.3] | 100.0 [100.0, 100.0] | 72.7 [52.2, 91.3] |
| number-scale (catch) | 47 | 66.0 [51.1, 79.2] | 70.2 [54.2, 84.4] | 89.4 [79.6, 97.8] | 70.2 [54.2, 84.4] |
| unit (catch) | 47 | 91.5 [81.4, 98.2] | 91.5 [81.4, 98.2] | 91.5 [81.4, 98.2] | 91.5 [81.4, 98.2] |
| date (catch) | 54 | 87.0 [77.8, 95.3] | 87.0 [77.8, 95.3] | 96.3 [90.0, 100.0] | 87.0 [77.8, 95.3] |
| version (catch) | 44 | 79.5 [65.9, 91.1] | 81.8 [69.0, 92.5] | 86.4 [73.9, 95.9] | 81.8 [69.0, 92.5] |
| name-near (catch) | 13 | 84.6 [64.3, 100.0] | 84.6 [64.3, 100.0] | 84.6 [64.3, 100.0] | 84.6 [64.3, 100.0] |
| exact (false reject) | 38 | 2.6 [0.0, 9.7] | 2.6 [0.0, 9.7] | 5.3 [0.0, 11.9] | 2.6 [0.0, 9.7] |
| format-number (false reject) | 42 | 23.8 [12.5, 35.7] | 23.8 [12.5, 35.7] | 33.3 [18.6, 47.8] | 23.8 [12.5, 35.7] |
| format-date (false reject) | 47 | 34.0 [0.0, 76.2] | 34.0 [0.0, 76.2] | 68.1 [45.0, 89.1] | 34.0 [0.0, 76.2] |
| format-version (false reject) | 46 | 100.0 [100.0, 100.0] | 100.0 [100.0, 100.0] | 100.0 [100.0, 100.0] | 100.0 [100.0, 100.0] |
| trim (false reject) | 44 | 2.3 [0.0, 7.6] | 2.3 [0.0, 7.6] | 2.3 [0.0, 7.6] | 2.3 [0.0, 7.6] |
| in-context swaps (catch) | 80 | 70.0 [59.3, 79.7] | 73.8 [63.2, 82.9] | 81.2 [71.3, 90.1] | 73.8 [63.2, 82.9] |
| **pooled catch** | | 78.7 [72.1, 84.6] | 81.3 [74.9, 87.1] | 91.4 [85.6, 95.9] | 81.3 [74.9, 87.1] |
| **pooled false reject** | | 32.6 [24.8, 40.8] | 32.6 [24.8, 40.8] | 41.8 [35.1, 46.9] | 32.6 [24.8, 40.8] |

## T1 against (a)

| System | Sign test vs (a): wins / losses / one-sided p | False-reject rise: point / upper | No-rise | T1 |
| --- | --- | --- | --- | --- |
| (a) legacy | 0 / 0 / 1.0000 | +0.0 / +0.0 | held | missed |
| (b) typed guards | 5 / 0 / 0.0312 | +0.0 / +0.0 | held | missed |
| (c1) + flag | 22 / 0 / 0.0000 | +9.2 / +13.8 | broken | missed |
| (c2) + R > r* | 5 / 0 / 0.0312 | +0.0 / +0.0 | held | missed |

## Kill rule against (b)

| System | Sign test vs (b): wins / losses / one-sided p | False-reject rise: point / upper | No-rise | T1 |
| --- | --- | --- | --- | --- |
| (c1) + flag | 19 / 0 / 0.0000 | +9.2 / +13.8 | broken | missed |
| (c2) + R > r* | 0 / 0 / 1.0000 | +0.0 / +0.0 | held | missed |
