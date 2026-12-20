# Release risk of the number-prefix guard

Fixed on 2026-12-20, before the guarded build was measured.

## Change under test

The cherry-pick of `b115ab2` in `crates/lumen-verify/src/claims.rs`: a number prefix is no longer a verbatim quote, and short numbers and number prefixes are no longer exempt from the word-swap guard. It changes code that decides `supported`, so the recorded release risk (0.0490, margin 0.36) no longer covers the build.

"Before" is `ee92391652466fa284bd683d8829b34f60a7a42f`. "After" is the head of the Stage 0 branch. The model is `nli-deberta-v3-xsmall` at the shipped margin.

## Measurement

`.github/workflows/release-risk.yml`, one job on a Linux runner, both builds.

- One logged read of the RAGTruth fit split. The run stops if the records hash is not `FIT_RECORDS`.
- Release risk: `lumen verify` over the 1,590 requests, read by `ragtruth_risk.py measure --product`.
- Floors: the `floors` command of `benchmarks/verify-speed/speed.py` on the verdicts of its `run` command, as the 2026-12-15 addendum of the release-risk prereg fixes them.
- Also reported, before against after: released answers, errors, coverage, and the number of answers whose verdicts or release changed.

## Rule

The guard ships only if "after" has all of:

1. fit release risk at most 0.05 as a point estimate, with the 95% interval reported;
2. human-label agreement at least 94 of 100;
3. swap agreement at least 101 of 106.

If it passes, the result, the reads ledger lines, a claims-ledger row and the new fingerprint are committed. If it fails, the result is committed and the guard alone is reverted. The guard, the margin and the cap are not tuned in either case.

"Before" should land near 0.0490. A difference is reported as a platform difference and nothing is adjusted. There is one scored run. A run that breaks before producing a number may be fixed and repeated, and the pull request says so.
