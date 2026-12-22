# Release risk with the Stage 1b text helper

Label types: measured (floors, counts, timings); human-labelled by the RAGTruth annotators (release risk). Fit split only. One run: `release-risk` workflow, run 50985788616, commit `f74f4f44acda3d4784e817070d78f16e459442ad`, Linux runner. Model `nli-deberta-v3-xsmall`, margin 0.36, 1,590 RAGTruth fit answers.

Stage 1b adds `written_words` to `crates/lumen-core/src/text.rs`, and `words` now uses it. That file decides `supported`, so the recorded figure no longer covered the build and `python/lumen_lab/release_risk.py` asks for a new one. The cap of 0.05 is unchanged.

| | Before (`61caac8`) | After (`f74f4f4`) |
| --- | ---: | ---: |
| Released answers | 1,280 | 1,280 |
| Released with a labelled hallucination | 63 | 63 |
| Release risk | 0.0492 | 0.0492 |
| 95% cluster bootstrap | 0.0352 to 0.0643 | 0.0352 to 0.0643 |
| Coverage | 0.8050 | 0.8050 |
| Human-label agreement (floor 94 of 100) | 94 | 94 |
| Swap agreement (floor 101 of 106) | 101 | 101 |

Verdicts changed in 0 answers. No answer is newly released and none is no longer released.

The point estimate, 0.04921875, is under the cap. The upper end of the interval, 0.0643, is above it, so this does not show that the true risk is under 0.05. Both floors are met with no slack. No lower risk is claimed, and this says nothing about the injection detector's accuracy.

## Names in the run

The workflow has a fixed purpose text and fixed file names from the number-guard measurement. The two new lines of `benchmarks/reference/ragtruth-qa.reads.jsonl` therefore say "Stage 0: release risk of the number-prefix guard, before and after" with milestone `stage-0`, but they belong to this run, as their commit shows. The artifact files `number-guard-before.json`, `number-guard-after.json` and `number-guard-diff.json` are committed unchanged under the names below.

## Timings

`lumen verify` over the 1,590 requests, before then after:

```
verify: 1590 requests, 11356 sentences, 1618.180 s, 7.0 sentences/s, p50 752.7 ms, p95 2847.4 ms
verify: 1590 requests, 11356 sentences, 1641.181 s, 6.9 sentences/s, p50 767.0 ms, p95 2900.5 ms
```

One run of each, so the difference in time is not a speed measurement.

Figures: `stage-1b-release-risk-before.json`, `stage-1b-release-risk-after.json`, `stage-1b-release-risk-diff.json`.
