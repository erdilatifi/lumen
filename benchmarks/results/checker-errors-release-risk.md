# Release risk with failing checkers reported

Label types: measured (floors, counts, timings); human-labelled by the RAGTruth annotators (release risk). Fit split only. One run: `release-risk` workflow, run 51108371400, commit `585007a9bd4bbcd0ef2a1a445bdd804255620ad5`, Linux runner. Model `nli-deberta-v3-xsmall`, margin 0.36, 1,590 RAGTruth fit answers.

A checker that fails is now reported as an error instead of a verdict. The change edits `crates/lumen-verify/src/check.rs` and `crates/lumen-verify/src/claims.rs`. Those files decide `supported`, so the recorded figure no longer covered the build and `python/lumen_lab/release_risk.py` asks for a new one. The cap of 0.05 is unchanged.

| | Before (`fcf870d`) | After (`585007a`) |
| --- | ---: | ---: |
| Released answers | 1,280 | 1,280 |
| Released with a labelled hallucination | 63 | 63 |
| Release risk | 0.0492 | 0.0492 |
| 95% cluster bootstrap | 0.0352 to 0.0643 | 0.0352 to 0.0643 |
| Coverage | 0.8050 | 0.8050 |
| Human-label agreement (floor 94 of 100) | 94 | 94 |
| Swap agreement (floor 101 of 106) | 101 | 101 |

Verdicts changed in 0 answers. No answer is newly released and none is no longer released.

The point estimate, 0.04921875, is under the cap. The upper end of the interval, 0.0643, is above it, so this does not show that the true risk is under 0.05. Both floors are met with no slack. No lower risk is claimed. The run shows that ordinary verdicts did not move; it does not exercise a failing checker, which the tests in `crates/lumen-verify/tests/checker.rs` do.

## Names in the run

The workflow has a fixed purpose text and fixed file names from the number-guard measurement. The last two lines of `benchmarks/reference/ragtruth-qa.reads.jsonl` therefore say "Stage 0: release risk of the number-prefix guard, before and after" with milestone `stage-0`, but they belong to this run, as their commit shows. The artifact files `number-guard-before.json`, `number-guard-after.json` and `number-guard-diff.json` are committed unchanged under the names below.

## Timings

`lumen verify` over the 1,590 requests:

```
verify: 1590 requests, 11356 sentences, 2474.279 s, 4.6 sentences/s, p50 1159.3 ms, p95 4331.5 ms
verify: 1590 requests, 11356 sentences, 2471.165 s, 4.6 sentences/s, p50 1159.4 ms, p95 4364.1 ms
```

One run of each, so the difference in time is not a speed measurement.

Figures: `checker-errors-release-risk-before.json`, `checker-errors-release-risk-after.json`, `checker-errors-release-risk-diff.json`.
