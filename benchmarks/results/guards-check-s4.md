# Typed-guard check sets, test half

This is the second read of this half; the first is `guards-check.md`. The rule is `docs/prereg/2026-12-08-grounding-s4-guards.md`. Measured once at commit `9c90ac6b3a8834e6ccad0f4a1840f86f481fb817`. Rates with two-sided 95% Clopper-Pearson intervals; a kind ships when both lower bounds are at least 80.0%.

| Kind | Fires on firing items | Holds on holding items | Fired as its own kind | Ships |
| --- | --- | --- | --- | --- |
| number | 36/36 [90.3%, 100.0%] | 44/44 [92.0%, 100.0%] | 36 | yes |
| unit | 48/49 [89.1%, 99.9%] | 50/51 [89.6%, 100.0%] | 6 | yes |
| date | 48/57 [72.1%, 92.5%] | 56/56 [93.6%, 100.0%] | 48 | no |
| version | 38/42 [77.4%, 97.3%] | 38/38 [90.7%, 100.0%] | 36 | no |
| identifier | 41/45 [78.8%, 97.5%] | 46/50 [80.8%, 97.8%] | 36 | no |
| entity | 47/55 [73.3%, 93.5%] | 50/53 [84.3%, 98.8%] | 47 | no |

Reworded firing items (exploratory; expected to hold by the 60% overlap rule):

| Kind | Held |
| --- | --- |
| number | 9/15 [32.3%, 83.7%] |
| unit | 9/15 [32.3%, 83.7%] |
| date | 15/15 [78.2%, 100.0%] |
| version | 9/14 [35.1%, 87.2%] |
| identifier | 12/15 [51.9%, 95.7%] |
| entity | 12/13 [64.0%, 99.8%] |

Misses: 34, listed in `guards-check.json`.
