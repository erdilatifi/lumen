# Phase 7 spec review

Elephant–Goldfish review of `phase-07-cascade-high.md`. Two passes; the second found nothing new that changes the design, so a third was not needed.

## Pass 1 (Goldfish: read the spec alone, no context)

### F1. The T5 population is not named

- Issue: §4.9 says "sentence AUROC" without saying which sentences.
- Why: calibration has 2,166 answers but only 360 primary answers are run; a reader could assume all of them.
- Scenario: a later phase reruns on all 2,166 and compares to this number as if it were the same population.
- Change: §4.9 now says the population is the checkable sentences of the 360 primary answers.

### F2. Two LTT families in one read invite selection on calibration

- Issue: §4.7 runs LTT on both the cascade and xsmall-only reports, "so Phase 8 may choose either path".
- Why: choosing the path after seeing both calibration tables is selection on calibration, and the Phase 8 lock bound would then be optimistic.
- Scenario: xsmall-only passes one more step, Phase 8 picks it, and the lock read inherits a choice made on the calibration numbers.
- Change: the pre-registration binds the cascade path for Phase 8. The xsmall-only table is descriptive and is not eligible for the lock read.

### F3. Band comparison: raw score in Rust, rounded score in the lab

- Issue: the band selection uses report scores (rounded to 3 decimals); the runtime compares the unrounded `check.score`.
- Why: a sentence exactly at a boundary could be routed differently.
- Scenario: xsmall scores 0.19996; the report shows 0.2 and the lab counts it as in band, the runtime does not.
- Change: the runtime compares the rounded score, the same `round` the report uses, so the lab and the runtime agree by construction.

### F4. First-request load time is hidden in p50

- Issue: the lazy load of the large backend lands on one answer.
- Why: p50 is robust to one outlier, but a reader may think load time is included or excluded.
- Change: §4.9 reports the load time separately (from the run's stderr timing) and states that p50 includes it on one answer only.

## Pass 2 (Elephant: read with the code and the roadmap)

### F5. `high` displays standard verdicts in this phase

- Issue: roadmap §3.6 says `high` shows "sentences above the certified threshold".
- Why: that threshold needs labels and `lumen certify` (Phase 8); Phase 7 cannot ship it.
- Scenario: a user reads `assurance: "high"` in a report and assumes α = 1%.
- Change: §4.4 states the report stays uncertified and the book page says `high` in this release is the cascade with standard display; the α = 1% claim arrives only with a certificate.

### F6. Subset re-judging must keep sentence order

- Issue: §4.4 re-judges only escalated sentences in their own batch pass.
- Why: `judge_all` maps a slice of sentences to checks by position.
- Change: the escalated subset is cloned with its original indices and written back by index; a test asserts out-of-band sentences keep their first-pass check.

### F7. Guard must see the small backend already resident

- Issue: the guard reads free memory at the time of the lazy load.
- Why: that is correct (the small backend is already loaded, so free memory already accounts for it), but the spec did not say so.
- Change: §4.5 states the guard runs at load time on current free memory.

No finding in pass 2 changed the data plan, the band rule or the acceptance criteria.
