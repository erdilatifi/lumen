# Capability evaluation, addendum 6

Dated 2026-12-21. Written after the scored run 50780878105 and before any rerun. It changes how the selection data of H-E is simulated. It changes no hypothesis, endpoint, rival, configuration, grid, seed, margin, metric, statistic, selection rule, pass rule or safety rule, and no split.

## F1. The defect

H-E chooses the GPTCache variant on repeats drawn from the sim-holdout slice. The harness simulated that slice alone, one collection at a time. A collection's sim-holdout slice is too small for the label model to collect enough control answers, so no claim of it was ever trusted: every seed had 0 holdout repeats with a trusted label (checked on seeds 0 to 4 with the committed dev shards, which hold no text and no score of a rival). Each rival's selection score was therefore empty, addendum 3 C2 listed every rival as `not run (not measured)`, and H-E had no outcome. Runs 50629629329 and 50780878105 both ended this way.

## F2. The fix

For selection, a collection's simulation now replays the report slice first, with its repeats, and then the sim-holdout slice with its repeats. The reviewers' reliability is learned by the time the sim-holdout claims arrive. Only repeats of sim-holdout claims are scored for selection, and the two slices share no claim. The report side, including Lumen's arm and each rival's primary value, is simulated exactly as before.

On seed 0 this gives 494 sim-holdout repeats with a trusted label. Two of the eleven collections still have none and add nothing to the selection score. A rival's cache also holds the labels released for report claims while sim-holdout repeats are selected on, as a cache in use would.

## F3. Rerun

No capeval run is started for this addendum. H-E is measured in the next preregistered scored run, at a `main` commit that holds this change. That run goes beyond the preregistration's one reason for a rerun, a failing harness self-check: this defect was found by reading a result, as `not run`, and reproduced by a unit test. It is recorded here as a deviation.

**What was known when this was written.** Of run 50780878105, H-E's committed values: Lumen's error on repeats (0.294) and stale-serve rate, and each GPTCache arm's stale-serve rate. No GPTCache error value on either slice was written by either run.
