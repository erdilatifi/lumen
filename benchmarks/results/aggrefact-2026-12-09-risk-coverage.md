# Risk-coverage report on LLM-AggreFact dev

System `probe@923adf885082ecb23e650f7a68c25f69030dfa0a` (no product run joined; `p` is the product score), 9585 claims, dev-A 5750 and dev-B 3835. Thresholds are fitted on dev-A by a fixed sequence under a one-sided Clopper-Pearson bound (delta 0.05) and applied unchanged to dev-B. The test split was not read. Rule: `docs/prereg/2026-12-09-two-sided-abstention.md`.

Coverage is the share of dev-B claims decided; precision is the share of those that are right. Intervals are 95% Clopper-Pearson. A side is certified if the one-sided lower bound of its dev-B precision is at least the level and it decides at least 1% of dev-B.

| precision level | side | signal | dev-A coverage % | dev-B coverage % | dev-B precision % | lower bound % | certified | all-dev point frontier % |
| ---: | --- | --- | ---: | --- | --- | ---: | --- | ---: |
| 0.90 | supported | full | 32.2 | 32.7 [31.2, 34.2] | 90.4 [88.7, 92.0] | 88.9 | no | 34.9 |
| 0.90 | unsupported | not_p | 0.0 | 0.0 [0.0, 0.1] | n/a | n/a | no | 0.0 |
| 0.90 | overall | both | | 32.7 [31.2, 34.2] | 90.4 [88.7, 92.0] | 88.9 | no | |
| 0.95 | supported | p | 4.9 | 5.4 [4.7, 6.1] | 96.1 [92.5, 98.3] | 93.1 | no | 11.2 |
| 0.95 | unsupported | not_p | 0.0 | 0.0 [0.0, 0.1] | n/a | n/a | no | 0.0 |
| 0.95 | overall | both | | 5.4 [4.7, 6.1] | 96.1 [92.5, 98.3] | 93.1 | no | |
| 0.98 | supported | p | 0.0 | 0.0 [0.0, 0.1] | n/a | n/a | no | 4.3 |
| 0.98 | unsupported | not_p | 0.0 | 0.0 [0.0, 0.1] | n/a | n/a | no | 0.0 |
| 0.98 | overall | both | | 0.0 [0.0, 0.1] | n/a | 0.0 | no | |

## Verdict

The two-sided change is not met: at 95% the unsupported side is not certified and the overall dev-B coverage (5.4%) does not exceed the supported side alone (5.4%) with a lower bound of 93.1%.

## Dev-A claims decided at 95% by each candidate signal

- supported: `p` 279, `score` 279, `atom_score` 181, `cover_score` 250, `mean_sentence` 231, `full` 275
- unsupported: `not_p` 0, `not_score` 0, `not_atom_score` 0, `novel_mass` 0, `guards` 0, `not_full` 0

## Point precision of the highest-ranked claims, all of dev (description only)

| side | signal | top 100 % | top 300 % | top 1000 % |
| --- | --- | ---: | ---: | ---: |
| supported | `p` | 100.0 | 98.7 | 95.0 |
| supported | `score` | 100.0 | 98.7 | 95.0 |
| supported | `atom_score` | 100.0 | 98.3 | 94.5 |
| supported | `cover_score` | 100.0 | 98.0 | 94.6 |
| supported | `mean_sentence` | 100.0 | 98.0 | 95.0 |
| supported | `full` | 100.0 | 99.0 | 95.1 |
| unsupported | `not_p` | 24.0 | 49.7 | 72.5 |
| unsupported | `not_score` | 24.0 | 49.7 | 72.5 |
| unsupported | `not_atom_score` | 26.0 | 38.7 | 67.4 |
| unsupported | `novel_mass` | 89.0 | 75.3 | 71.6 |
| unsupported | `guards` | 24.0 | 54.3 | 74.3 |
| unsupported | `not_full` | 84.0 | 84.7 | 82.0 |
