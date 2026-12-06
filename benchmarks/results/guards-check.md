# Typed-guard check sets, test half

Measured once at commit `c45a6e0eb1fea863b85bba8b008367fffcad9a99`. Rates with two-sided 95% Clopper-Pearson intervals; a kind ships when both lower bounds are at least 80.0%.

| Kind | Fires on firing items | Holds on holding items | Fired as its own kind | Ships |
| --- | --- | --- | --- | --- |
| number | 36/36 [90.3%, 100.0%] | 44/44 [92.0%, 100.0%] | 36 | yes |
| unit | 43/49 [75.2%, 95.4%] | 50/51 [89.6%, 100.0%] | 1 | no |
| date | 48/57 [72.1%, 92.5%] | 56/56 [93.6%, 100.0%] | 48 | no |
| version | 35/42 [68.6%, 93.0%] | 38/38 [90.7%, 100.0%] | 33 | no |
| identifier | 31/45 [53.4%, 81.8%] | 47/50 [83.5%, 98.7%] | 26 | no |
| entity | 47/55 [73.3%, 93.5%] | 50/53 [84.3%, 98.8%] | 47 | no |

Reworded firing items (exploratory; expected to hold by the 60% overlap rule):

| Kind | Held |
| --- | --- |
| number | 9/15 [32.3%, 83.7%] |
| unit | 7/15 [21.3%, 73.4%] |
| date | 15/15 [78.2%, 100.0%] |
| version | 11/14 [49.2%, 95.3%] |
| identifier | 12/15 [51.9%, 95.7%] |
| entity | 12/13 [64.0%, 99.8%] |

Misses: 51, listed in `guards-check.json`.
