# Release risk with the number-prefix guard

Label types: measured (floors, counts, timings); human-labelled by the RAGTruth annotators (release risk). Rule, fixed before the run: `docs/prereg/2026-12-20-number-guard-release-risk.md`. One scored run: `release-risk` workflow, run 50618402815, commit `31cc295`, Linux runner. Model `nli-deberta-v3-xsmall`, margin 0.36, 1,590 RAGTruth fit answers.

| | Before (`ee92391`) | After |
| --- | ---: | ---: |
| Released answers | 1,281 | 1,280 |
| Released with a labelled hallucination | 63 | 63 |
| Release risk | 0.0492 | 0.0492 |
| 95% cluster bootstrap | 0.0352 to 0.0642 | 0.0352 to 0.0643 |
| Coverage | 0.8057 | 0.8050 |
| Human-label agreement (floor 94 of 100) | 94 | 94 |
| Swap agreement (floor 101 of 106) | 101 | 101 |

Verdicts changed in 8 answers. No answer is newly released and one is no longer released.

The guard passes the rule. The point estimate is under the cap of 0.05 and the upper end of the interval, 0.0643, is above it, so this does not show that the true risk is under 0.05. Both floors are met with no slack. The error count is the same before and after: this run does not show that the guard lowers the release risk.

The build without the guard reads 0.0492 (63 of 1,281) here, against 0.0490 (63 of 1,285) on record from another machine, with the same deciding files. It is reported as a platform difference; nothing was adjusted.

## Timings

`lumen verify` over the 1,590 requests, before then after:

```
verify: 1590 requests, 11356 sentences, 1663.304 s, 6.8 sentences/s, p50 772.5 ms, p95 2924.7 ms
verify: 1590 requests, 11356 sentences, 1626.928 s, 7.0 sentences/s, p50 755.9 ms, p95 2882.9 ms
```

One run of each, so the difference in time is not a speed measurement.

Figures: `number-guard-release-risk-before.json`, `number-guard-release-risk-after.json`, `number-guard-release-risk-diff.json`.
