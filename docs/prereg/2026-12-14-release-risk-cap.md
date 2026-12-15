# Bringing the release risk back under the cap

Fixed on 2026-12-14, before any candidate below was built, replayed or scored.

## What is already known

`main` at `068d867` reads 0.0511 RAGTruth fit release risk at the shipped margin (ledger rows 84 to 96, `benchmarks/results/btm-b3-prechecks.md`). The set-cover premise (`5f16610`, merged in `bb1e35e`) is the cause: without it the product reads 0.0484. The cap is 0.05. No release tag contains the change.

The fit split has now been used to find the cause and will be used again to pick the repair, so the risk of the chosen candidate is a fitted figure, not an estimate on unseen data. The intervals in ledger row 85 already span the cap.

## Candidates

The model is `nli-deberta-v3-xsmall`, supported threshold 0.5, shipped margin 0.35. Every candidate only tightens what counts as `supported`.

- **a, margin.** Set-cover kept, the NLI margin raised to one of 0.36, 0.37, 0.38, 0.39, 0.40, 0.41, 0.42, 0.43, 0.44 or 0.45.
- **b1, cover bar.** Margin 0.35. The set-cover premise counts only when it scores at least 0.5 plus a bar c, with c one of 0.36 to 0.49 in steps of 0.01 and never below the margin in use. A cover score that would otherwise settle the claim but falls short of the bar is discarded.
- **b2, cover only for unsupported claims.** Margin 0.35. The set-cover premise is read only when no earlier premise reaches 0.5, so it can no longer raise a claim that is already above the threshold but inside the margin.
- **c, revert.** The set-cover premise is removed.

No other candidate is added after a number is seen.

## Measurement

- **Release risk** comes from the product: `lumen verify` over the 1,590 requests of the logged fit export (records sha `c3517433065c`), read by `ragtruth_risk.py measure --product`. The records and reports stay on the machine that made them.
- **Screening** within a family may be done by replay: margins from one product build at 0.45, and b1 and b2 from the recorded per-sentence reports of `main` and of the build without set-cover. A replay only picks which grid value goes forward. The value that goes forward is the smallest margin, or the smallest bar, whose replayed risk is at most 0.05. It is then built and measured on all 1,590 requests, and if the product reads above 0.05 the next grid value is built.
- **Dev score** is AggreFact balanced accuracy, mean of the 11 subsets, 1,000 claims per subset, seed 0, from one `aggrefact.yml` run that holds every finalist and `main`. No test split is read.
- **Floors** are the 100 human-labelled claims (`claims-human-adjudicated.jsonl`) and the 106 swap claims (`claims-swaps.jsonl`), run through the same product build.

## Rule

Among the finalists whose fit risk is at most 0.05, whose human-label agreement is at least 94 of 100 and whose swap agreement is at least 101 of 106, ship the one with the highest dev balanced accuracy. On an exact tie ship the one that changes less code, revert first. If no finalist passes, revert.

## Guard

Whatever is shipped, continuous integration fails when the recorded release risk of the shipped default is above 0.05, or when the code and configuration that decide `supported` change without a new recorded figure.

## Addendum, 2026-12-15: where the floors are read

Added after the local floor figures were seen. "Run through the same product build" names no machine. The record does: the 101 of 106 swaps bar is read by `verify-speed` (`benchmarks/results/aggrefact-2026-12-08-stage2-gated.md`), which runs on a Linux runner. The floors are therefore read by that workflow's method on the same candidate commits, all in one job. Local batch reads are diagnostics. Candidates, bars and the rule are unchanged.

The local read was also wrong for the floor, whatever the machine. Batch `lumen verify` splits swap w008 (`Parse a small number of HTTP requests. 4.`) into two sentences, and the local script required both to be `supported`. A floor counts one verdict per whole claim, so a local batch read is not valid for it. The `floors` command of `benchmarks/verify-speed/speed.py` refuses verdicts that are not one per labelled claim.

The cap applies to the point estimate, as the rule above says. The chosen candidate's fit risk is 0.0490 with a 95% interval of 0.0351 to 0.0637, so the upper bound is above 0.05 and the cap is not met with room to spare.

