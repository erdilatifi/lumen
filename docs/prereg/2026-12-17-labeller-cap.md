# Per-labeller weight cap and trigger-scan probes (C15 build)

Fixed on 2026-12-17, before the CI run of this pull request. It adds to `docs/prereg/2026-12-15-learn-sim.md`, its S6 and S7 addenda and `docs/prereg/2026-12-17-replay-rule.md`. A later change is a new dated addendum, never an edit.

## What changed in the code, and why

Design 8.2 (T3) promises that no labeller carries more than 25% of the trusted-label weight in a training run, and that the G1 probe suite is extended with trigger-scan probes. The deep review found neither built (capability C15 of `docs/prereg/2026-12-16-capability-eval.md`).

1. **Influence cap.** `lumen-stats::influence::cap` is applied to the adapter export, the re-ranker's training and replay queries, the end-to-end G3 claims of the re-ranker and the held claims of the adapter's G3 and G4. In the learn-sim pipeline, a trusted label reaches the arms only if the released set stays within the limit; a label that would push a labeller over it waits and is offered again the next day. The limit is `max(0.25, 1/k)` for `k` carriers, so a set with fewer than four labellers is held to an equal share and a single labeller is never cut. Released labels are never taken back.
2. **Trigger scan.** `lumen-lab learn gate` appends three random rare tokens to every G1 floor claim and fails a candidate that flips more verdicts than the champion over the same tokens. `passed` needs the scan.

No gate threshold changes: the swaps and human floors, kappa 0.60, the RAGTruth cap 0.05, G2, G3's alpha and noise floor, and G4's p all keep their values.

## What the learn-sim run may change, stated before it is read

The arms of learn-sim receive the trusted labels the pipeline releases. With 20 labellers and random assignment a labeller rarely nears 25% of a set of any size, so the cap is expected to bind only in the first days, when the released set is small, and in runs with `labellers` below 20. Where it binds, labels arrive later than before, so the arm statistics (H1 to H9, L1, L2, V5) can differ from the recorded runs. The run summaries gain the keys `released`, `deferred`, `max_labeller_share` and `labeller_limit`.

Rules fixed now, not adjusted after a number is seen:

1. Every bar of H1 to H9 and of V1 to V6 is unchanged. A bar that passed in the recorded run and fails after this change is reported as failed, with the cause, and the bar is not moved.
2. C15's learn-sim rule is `max_labeller_share` of at most 0.25 in every team-mode run of H5 (and of the other team-mode runs, reported without a bar), counting only runs whose released set has at least four labellers.
3. The label model's own numbers (V2 trusted-label error, V3 coverage, PM-2, PM-3) do not read the released set and must reproduce exactly. A change there is a bug.
4. The committed `benchmarks/results/learnsim/linux-*.json` files stay as the record of the runs before this change. The pull request's run is compared with them and the differences, or their absence, are written in `benchmarks/results/learnsim/README.md` with the run id.

## What the trigger scan must show

The champion is compared with itself, so it cannot fail the scan. For the exported base model of the adapter job (`base-export`) the gate report records its flips and the champion's over three tokens per run; the rule is the one in design 8.2, not a measured threshold. The flip counts are reported as they come out; no token list is tuned.
