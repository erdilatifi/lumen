# Phase 9 spec review

## Pass 1 (Goldfish: read the spec alone, no context)

### F1. Two staleness rules overlap

- Issue: §4.3 has a rule for "no batch 2w / r days after init", while R4 already says no labels means `unmonitored`.
- Why: Two rules for one state are hard to test, and the second one is never reached.
- Scenario: A monitor is initialised and nothing is added. R4 says `unmonitored (no labels yet)` on day 0. The 2w / r rule would only change the reason text.
- Change: Drop the init rule. Stale means the last batch with at least one label is older than w / r days.

### F2. `exact` mode looks certified

- Issue: §4.7 releases exact quotes under `report.certificate` with nothing to say they are outside the certificate.
- Why: A client reading `certificate.released` would trust uncertified text.
- Scenario: In alarm with `--on-alarm exact`, a client shows the certified badge on verbatim quotes.
- Change: In `exact`, `certificate.released` is `false`, and `monitor.action` is `exact` with a notice that says the text is released by exact quote, not by the certificate.

### F3. State cannot be recomputed from counts

- Issue: §6 says the state is recomputed from stored batches, but §4.5 stores only counts per batch.
- Why: Log-wealth depends only on counts, but the alarm index depends on the order of the observations.
- Scenario: A batch of 40 with 6 flags crosses mid-batch. From the counts alone, the alarm label index is unknown.
- Change: Each batch stores `outcomes`, a string of `0` and `1` in observation order. Load replays it, and `labels`, `flagged`, `log_wealth` and `alarm` must match.

## Pass 2 (Elephant: read with the roadmap, Phase 6 and Phase 8)

### F4. Controls must not become observations

- Issue: §4.4 turns "each answer released" into an observation, but Phase 8 batches plant controls whose labels are known.
- Why: Controls are planted errors. Counting them would raise the flagged rate and fire false alarms.
- Scenario: A batch of 30 answers with 4 planted controls adds 4 sure flags. The stream alarms on a healthy deployment.
- Change: Observations come from real items only. Controls give the batch miss rate only.

### F5. Stream labels must be fresh

- Issue: Nothing stops a stream batch from sampling the same recorded requests the certificate was built from.
- Why: Calibration answers say nothing about drift after issue, and reusing them biases the stream toward healthy.
- Scenario: `certify sample --from-log` is run again on the same log, and half the batch repeats the certificate's items.
- Change: `monitor add` refuses a batch whose item request ids overlap the certificate run's items or an earlier batch.

### F6. The conservative case needs a number

- Issue: §4.1 says the m_u correction can alarm at true error α, but gives no size.
- Why: Users need to know whether a healthy deployment with good reviewers will see alarms.
- Scenario: Reviewers miss 1%, the true error is exactly α, the flagged rate is 0.0495 > θ₀ = 0.0475.
- Change: The simulation reports this row (exploratory), and `docs/statistics.md` states it.

Pass 3 not needed: no open findings after pass 2.
