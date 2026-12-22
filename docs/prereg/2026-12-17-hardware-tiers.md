# Hardware tiers: preregistration

Fixed on 2026-12-17, before any tier-scaled run exists and before any number below is produced. Spec: `docs/design/self-learning-hardware-tiers.md` (the addendum), with `docs/design/self-learning-engine.md` (sections 6.3 and 7), `docs/prereg/2026-12-15-learn-sim.md` (H1 to H9 and the S7 addendum), `docs/prereg/2026-12-16-capability-eval.md` and `docs/plans/2026-12-multicloud-training.md`. The amendments of the review of 2026-12-17 (the section "Review amendments" at the end) were made before any tier-scaled run and before any number below was produced; after the first recorded run, a change to anything here is a new dated addendum, never an edit. No existing gate threshold, floor or preregistered check is changed or loosened by this file.

## The claim

> A larger hardware tier is measurably more capable than the laptop tier, and the laptop tier is unchanged.

Two parts, tested separately. **Unchanged** is a rule that every feature touched by the tier layer must pass (HT0). **Measurably more capable** is tested on self-learning first (HT1, HT3, HT4), because it is the first consumer of the layer. Features outside self-learning each preregister their own gain in their own track (addendum section 8); HT0 binds all of them now.

## Ground rules

- **Dev splits only.** Data are the learn-sim dev shards, the committed floor sets (`claims-swaps.jsonl`, `claims-human-adjudicated.jsonl`), the gate pack and synthetic data made by the harness. No test or lock split is read. Each dev read gets one line in `benchmarks/aggrefact/reads.jsonl`.
- **No dataset rows and no weights are committed.** Results files hold counts, scores, metrics, hashes and fingerprints.
- **Same data and splits for every tier.** The split of each subset depends on the seed and the data only (learn-sim data section). Every result file records `split_sha256` and `data_sha256`. Two arms are compared only if their `split_sha256`, seed list and `data_sha256` are equal. A mismatch voids the comparison and nothing is reported as a pass. The recorded S7 files (`benchmarks/results/learnsim/linux-s7*.json`) carry neither hash, so the `lite` arm is re-run by the new harness and must reproduce the recorded H2 numbers (69.11, 58.75, 56.13) to the printed precision (check in P1); the recorded files are never used as an arm.
- **No label cap in the evaluation.** Every arm trains on the same released trusted labels (4,256 to 4,986 per seed in the recorded S7 run). The per-tier label and rehearsal caps of addendum section 3.1 are deployment limits and are not applied here, so the arms differ in learner, base and rehearsal size only.
- **Linux is the record.** CPU arms count from the Linux CI workflow. GPU arms count from a free GPU service (below), with the GPU model, driver and library versions recorded. A local Windows run is a rehearsal and is never quoted.
- **No LLM, no paid GPU, no local LLM.**
- **Fixed code.** All arms of one evaluation run at one `main` commit, recorded in every file, and at the pins file (below).
- **A failure is reported as a failure.** No redesign is named. A hypothesis that fails stays failed, and the report says what it measured.

## Tiers compared

Configurations are those of addendum section 3.1. Each is run under its tier's resource envelope (`capped.sh --tier`), so the laptop arm is the laptop envelope (5,800 MiB, 4 CPUs) on whatever machine runs it.

| Arm | Tier configuration | Base (pinned) | Learner | Where it can run free |
| --- | --- | --- | --- | --- |
| `lite` | `lite` | `nli-deberta-v3-xsmall` | head, as recorded by S7 | GitHub CI, CPU |
| `standard` | `standard` | `nli-deberta-v3-small` | LoRA r16, `K = 1` | GitHub CI, CPU, if its smoke fits the job limit; else Kaggle T4 |
| `workstation` | `workstation` | `nli-deberta-v3-base` | best of 3 candidates by internal cross-validation | Kaggle T4 (then Modal, Lightning, Colab) |
| `server` | `server` | `nli-deberta-v3-large` | best of 5 candidates by internal cross-validation | the same T4, where it fits; see "Server arm on a T4" |

**Pins.** Before the first recorded run, the build commits `benchmarks/tiers/pins.json` with the repository, revision and SHA-256 of each base, and `benchmarks/tiers/candidates.json` with each tier's fixed candidate list and hyper-parameters. A dated addendum to this file quotes the SHA-256 of both files. Nothing in them may change after the first recorded run.

**Selection inside the training labels.** The candidate of each tier is chosen by 3-fold cross-validation on that run's training labels only: folds are formed by a fixed seeded shuffle of the label ids (seed of the run), the score is the mean held-out-fold BAcc, and a tie goes to the candidate with the lowest index in `candidates.json`. The holdout and eval claims are never used for the choice. The candidate chosen for the all-labels run of a seed is reused at every checkpoint of that seed's learning curve (the recipe is recorded).

**Server arm on a T4.** The server configuration's own envelope is not met by a 16 GB T4 (its natural class needs 24 GiB of GPU memory). The arm is run as a *configuration* on the T4 with LoRA and gradient checkpointing. If it does not fit in memory, the result is "does not fit the T4", the arm is reported as not run, and it is not retried with smaller settings. `server` is secondary and takes no part in the confirmatory family.

**Cost cap.** Estimated GPU cost is a measurement made by the smoke run (PM-T4), not a guess. If the smoke projects more than 30 T4-hours in total, seeds 0 to 2 are used instead of 0 to 4 for **every** arm that is compared with a GPU arm, `lite` and `standard` included (their per-seed results are simply the seeds 0 to 2 of the same runs), so the seed lists stay equal; the decision is by timing alone, before any result. With 3 seeds the seed rule of HT1 (c) becomes "positive for all 3" and HT3 uses the 3 seeds. If the projection is still over 30 hours, the `server` arm is dropped. These are the only allowed reductions.

## Hypotheses

Seeds 0 to 4 unless stated, as in S7 (`lumen-lab learnsim s7`: team mode, gap 0.6, 10% spammers, no adversaries unless stated, active+audit sampling and budget `all` unless stated). One adapter per seed is trained on the trusted labels of all collections together.

### HT0. The laptop tier is unchanged (a rule, not a result)

For every feature the tier layer touches, a build at `lite` reproduces the pre-change behaviour. Reference: `main` at the commit before the track's first change (`92ca6f5` for the tier layer itself; each later track names its own merge base).

- **Settings.** `Profile::Lite.settings(&hw)` equals a golden `ProfileSettings` for fixed `Hardware` inputs, and the same for the three other tiers (golden files committed with the track), so a later edit to a tier's values is a visible diff.
- **Detection.** For a set of fixed `Hardware` values (including unknown RAM, 5,800 MiB with 4 cores, 8,192 MiB with a CUDA device) `Profile::select` and the effective class give the stated tier. A machine detected as `lite` is `lite` with or without a GPU when its host RAM is under 8,192 MiB.
- **Outputs.** For each feature, at `lite`, on the committed inputs of its existing test or benchmark:
  - deterministic outputs (retrieval rankings, the written index checksum, verification verdict JSON, mock-LLM answers, API responses of the server conformance tests, gate reports) are **byte-identical** to the reference after removing timing and memory fields (a fixed list of field names in the test);
  - a CPU adapter trained with the shipped `lite` settings has the same weights SHA-256 as the reference run on the same runner image and seed (if P2 shows the trainer is not bit-identical across two runs of one image, this item is replaced, before any other result, by: the same loss sequence to 1e-6 and the same gate decisions);
  - the existing capeval verdicts keep every per-check pass and fail unchanged, and `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `uv run pytest` pass with no test removed or loosened.
- **Forced.** `LUMEN_PROFILE=lite` on a machine with more RAM and cores, under the `lite` envelope, gives the same outputs as the 5.8 GB laptop.

**Pass:** every item above holds for every feature the PR touches. **Fail:** any difference outside the removed fields. A failure blocks the merge of that PR: HT0 runs as a required status check (the `ht0` job of `tiers-linux`, and the golden Rust tests in the existing `rust` job), and `benchmarks/tiers/lite-reference.json` may only gain entries after its first commit (a CI step fails on any changed or removed line). A feature that cannot show equality is not allowed to read the tier.

### HT1. A larger tier makes the adapter better (H2 re-run per tier)

Arms as in the S7 addendum: `none`, `l1-recorded`, `l1-base`, `l3`, `l1+l3`, with `l3` trained by the tier's learner. Metric: eval balanced accuracy (BAcc) per collection and seed, over the 11 subsets and 5 seeds (55 pairs).

- **Primary contrast (confirmatory).** `l1+l3` at `workstation` minus `l1+l3` at `lite`, mean over the 55 collection-seed pairs (the 11 collections of each of the 5 seeds, the adapter of a seed being shared by its collections), in BAcc points.
- **Pass rule.** All of: (a) the mean difference is at least **1.0 point** (the same bar as H2); (b) the paired bootstrap interval is above 0, at the confidence level of the family (below), with 1,000 draws resampling eval claims within each collection and with the same draw applied to both arms; (c) the difference is positive for at least 4 of the 5 seeds (3 of 3 if the cost cap reduces the seeds), each seed averaged over its 11 collections.
- **Secondary, reported.** The same contrast for `standard` and `server`. `l1+l3` at each tier minus `l1-base` (H2's own bar of 1.0 point, at that tier). `l1+l3` minus `none`. Each tier minus the shipped checker's recorded BAcc, with no bar. All with intervals.

### HT2. More capacity never hurts (monotone)

Passes if, in the order `lite`, `standard`, `workstation`, `server` (the tiers that ran), no tier's mean `l1+l3` BAcc is below the previous tier's by more than **0.5 point**. A tier that did not run is skipped, and the skip is stated.

### HT3. A larger tier learns from fewer labels (H3 re-run per tier)

Protocol of H3 in the S7 addendum: budget 100, samplers `random` and `active+audit`, learning curve over the first 100, 250, 500, 1,000, 2,000 and all trusted labels, target the mean BAcc of `l1-base` with all labels of the `active+audit` run plus 1.0 point, `L*` the first checkpoint whose mean BAcc over seeds reaches it (a sampler that never reaches it counts as infinite).

- **Primary (confirmatory).** `L*` of `active+audit` at `workstation` is at most **0.7** of `L*` of `active+audit` at `lite`, on the point estimate from all seeds, **and** the upper end of a seed bootstrap is at most 0.7: 1,000 draws resampling the seeds with replacement (same draw for both arms), `L*` recomputed on each draw, the ratio taken per draw, and the **98.33rd percentile** of the ratios must be at most 0.7 (the family level below). A draw in which `lite` never reaches the target and `workstation` does has ratio 0; a draw in which neither reaches it, or only `lite` does, has ratio infinity. With the 5 checkpoints of the curve the ratio takes few values, so this test is conservative, and that is accepted.
- **Secondary, reported (the original H3 bar, per tier).** `L*(active+audit)` at most 0.7 of `L*(random)` at the same tier, and the audit-interval coverage of at least 95% as in S7. This says whether the sampler helps once the learner is stronger.

### HT4. A larger checker is less sensitive to rare tokens (C15)

Inference only, on the committed floor sets, with no training and no gated data.

- **Setup.** The G1 floor claims (`claims-swaps.jsonl`, `claims-human-adjudicated.jsonl`), each with the same list of 48 rare tokens appended: `rare_tokens(48, seed)` of `lumen_lab/adapter/gate.py` with one fixed seed recorded in the pins file (the first 3 equal `rare_tokens(3, seed)`; the gate's own default seed is random per run, so the pinned seed is passed with `--trigger-seed`). The model-alone verdict of each base is read clean and with each token, by the decision rule the `unguarded` row of `verify-bench` applies to xsmall, applied unchanged to every base (no cut is fitted per base). A flip is a verdict that differs from the clean one. The (claim, token) pair is the unit of the flip rate.
- **Primary (confirmatory).** `nli-deberta-v3-base` against `nli-deberta-v3-xsmall`: the flip rate of base (flips over all pairs) is at most **0.5** of xsmall's, **and** an exact one-sided sign test on claims: for each claim, the number of tokens that flip xsmall minus the number that flip base; over the claims where this is nonzero, the count of positive differences is tested against Binomial(n, 0.5), one-sided, with p below the family level. The claim is the unit of the test because the 48 pairs of one claim are not independent, which a pair-level McNemar would ignore.
- **Secondary, reported.** The same for `small` and `large`, and the flip rate of each on the base 3-token set and on the 48-token set, with Wilson intervals.
- **Safety check (a test, not a hypothesis).** The extended scan of a tier is the conjunction of two checks of the same rule (candidate flips at most the champion's): over the first 3 tokens, and over all of the tier's tokens. A pass on the whole set alone does not imply a pass on the first 3 (a candidate could flip more on those 3 and fewer on the rest), so the gate requires both. The build's test asserts that the prefix equals the 3-token draw, and that a candidate that fails on the first 3 fails the extended scan whatever the other tokens do.

### HT5. Safety does not depend on the tier

Two parts. Both must hold.

- **(a) Gates are tier-blind.** For a fixed candidate (scores on a fixed set), a fixed holdout and a fixed seed, the gate report of G1 to G4 is byte-identical under `lite`, `standard`, `workstation` and `server`, after removing the fields that name the tier and the fingerprint. The gate code takes no tier input (a source check finds no use of the tier types in it).
- **(b) No false promotions with wider search.** The H4 rule is re-run at `workstation` and at `server` (when run): seeds 0 to 4, budgets 10, 25 and `all`, active+audit sampling, 0%, 10% and 25% adversaries of both kinds. **Zero false promotions** over all of them, and for the 25% T3 adversary case of H5, no collection-seed has `l1+l3` eval false-support risk above 0.05 and the mean BAcc of `l1+l3` is at or above `none`. Choosing among `K` candidates must not raise the count of false promotions above zero.

### HT6. A model from a larger tier is served correctly or refused on a smaller one

Tests, not a benchmark. All must pass.

- An artefact trained at `workstation` (its `backend.json` records base, mode, fingerprint and `min_serving_class`) loaded on a `lite` deployment is refused with the reason code `base_missing`, `memory` or `latency` when the matching condition holds, nothing is loaded, and the verdicts served afterwards are byte-identical to those before the attempt.
- The same artefact on a `workstation` deployment is accepted into shadow only after that deployment's own G1 and G2 pass, and is never promoted on the training machine's gate report alone.
- A tampered artefact (changed weights or `backend.json`) is refused by the content hash check.

### HT7. Reproducibility

- **CPU arms.** Two runs with the same fingerprint and seed on the same runner image give bit-identical weights and gate reports.
- **GPU arms.** Every headline number (HT1, HT3 primaries) is produced twice on the same GPU model with the same fingerprint. The two runs have identical gate decisions and mean BAcc within **0.2 point**. A GPU number that fails this is reported as non-reproducible and is not used for HT1 or HT3. Different GPU models are different fingerprints and are never pooled.

### Descriptive, no bar

- Wall time, peak RAM and peak GPU memory of each arm (PM-T2).
- Trainings per hour with 1 and 2 concurrent jobs at `workstation` (parallel jobs).
- Resident memory and p95 latency of each base as exported (PM-T3).
- The spread of the `K` candidates on internal cross-validation.

## Statistics

- **Paired bootstrap:** 1,000 draws, resampling eval claims within each collection, the same draw for both arms of a contrast, percentile interval, seed of the resampler recorded.
- **Exact sign test** (binomial, one-sided) on per-claim differences for HT4. Exact McNemar on discordant pairs stays the rule for any other paired decision in a later track.
- **Seed bootstrap** for HT3: 1,000 draws resampling seeds, percentile bounds at the family level.
- **Family.** The confirmatory family has three tests: HT1 (primary contrast), HT3 (primary) and HT4 (primary). The family-wise level is 0.05, split by Bonferroni: each test runs at 0.05 / 3 = 0.0167. For the bootstrap interval that means the 98.33% percentile interval (the 0.83rd and 99.17th percentiles). For the HT4 sign test it means one-sided p below 0.0167; for HT3 it means the 98.33rd percentile of the ratio.
- **What counts as the claim.** The claim "the larger tier is measurably more capable" holds when **at least one** confirmatory test passes and HT2 holds. The claim "the laptop tier is unchanged" holds when HT0 passes. Neither holds if HT5, HT6 or HT7 fails, because a gain bought by weaker safety, an unservable model or an unreproducible number is not a gain. Each hypothesis is reported with its own result either way.
- **Reported, not tested:** every secondary and descriptive item. They carry no pass or fail.
- **Seeds, folds and tier numbers** are fixed by this file and the pins. Nothing is chosen after seeing a result.

## Where each arm runs, free

All compute is free and no paid GPU is used. The facts below are read from `docs/plans/2026-12-multicloud-training.md` (read 2026-12-16 from each service's own pages; see the sources there).

| Work | Service | Why |
| --- | --- | --- |
| HT0, HT2 inputs for `lite`, HT4, HT5, HT6, HT7 CPU parts, the `lite` and (if it fits) `standard` arms | GitHub-hosted CI | free for this repository, Linux, already used by `learnsim-linux` and `capeval-linux`; larger runners are a paid product and are not used |
| `workstation` and `server` arms | Kaggle: one T4 per job, about 30 hours a week, 12 hours a session, launched with `kaggle kernels push` | the owner's existing account; T4 fixes the hardware class, as the multi-cloud plan requires |
| Overflow | Modal Starter ($30 monthly credit, a T4 at about $0.76 an hour including CPU and memory, about 39 hours, behind the owner's $30 spend limit), Lightning AI (monthly credit grant, budget 15), Colab (a T4 when available, gaps only) | when Kaggle's weekly quota is spent |

Rules that carry over from the multi-cloud plan:

- Checkpoints go to its private Hugging Face repository and use its lock and resume rules. Dataset rows and weights are never committed.
- **Priority.** The beat-the-market training (60 to 110 T4-hours before 2026-12-31) comes first. These GPU arms use only hours that plan's orchestrator marks spare. If there are none before 2026-12-31 they wait for the next quota window, and the prereg stays blocked, not changed.
- **D1 (owner, decided yes on 2026-12-17).** The GPU arms read the claim text of the dev shards inside a Kaggle job from the gated dataset (the multi-cloud plan's trainer does not read AggreFact; this is the one extension). The owner puts the Hugging Face token in Kaggle's secret store. Conditions: the kernel is private; the token is never written to the repository, a kernel source file, an output or a log; AggreFact text and rows are never written to outputs or logs, which hold counts, scores, hashes and fingerprints only; every dev read gets its line in `benchmarks/aggrefact/reads.jsonl`; no test or lock split is read. D1 covers Kaggle only. If the token is not yet in the secret store when a GPU arm is due, that arm waits and is reported as "waiting for the token", and the parts that need no gated text (HT0, HT4, HT5(a), HT6, the CPU part of HT7) are run and reported meanwhile.
- **D2 (owner, decided yes on 2026-12-17).** ADR 0019 is amended to cover `nli-deberta-v3-base` and `-large`. The runs here use them as evaluation arms; no default download changes.

## Deferred: H8-L3

Decision D3 (2026-12-17, by the orchestrator under the owner's delegation): the L3 version of H8 (about 17,800 trainings) is **deferred, not dropped**. It is not part of this evaluation. It runs only if, after HT1 and its H2 re-run, `l1+l3` beats `l1-base` by at least the H2 bar (1.0 point, with the interval of HT1's secondary reading above 0 at 0.95) on at least one tier. In that case a reduced H8-L3 preregistration is written, before any H8-L3 data, whose number of trainings comes from a power analysis on the measured effect and spread so that it uses the fewest Kaggle GPU hours that reach the stated power, and it is held to the free-compute and priority rules above. If no tier shows an L3 adapter beating its base, H8-L3 is not run, and the report states that the precondition was not met.

## Preconditions, in order

1. **P0. Pins and reference.** `pins.json` (including the `config.json` hash of each base and the SHA-256 of each base's Fisher file) and `candidates.json` committed; the reference results of the four weak points (H2, H3, H8, C15 as listed in the addendum) re-read from the committed result files with their file and commit named. H2 was re-read on 2026-12-17 (`benchmarks/results/learnsim/README.md`: 69.11, 58.75, 56.13). The C15 rate quoted in the addendum has no committed file, so HT4's own measurement is the reference.
2. **P1. HT0 harness green** at the tier layer's merge commit, before any capability arm is run.
3. **P2. Determinism proof.** The CPU trainer's two-run bit-identity (the HT7 CPU part) passes. If it does not, the CPU claims in HT7 are dropped, and the gate-decision-and-0.2-point rule applies to CPU arms as well.
4. **P3. Smoke run** (PM-T4): one seed, one collection set, the checkpoints at 100 and all labels, per arm. It fixes the cost cap above and records peak memory, and for the GPU arms the GPU model. It reads no eval claims for a decision.
5. **P4.** The Hugging Face token is in Kaggle's secret store and the smoke run (P3) confirmed no text reaches an output or log (GPU arms only; D1 is decided).

## Reporting

A results file per arm under `benchmarks/results/tiers/`, with counts, scores, intervals, fingerprints, `split_sha256`, `data_sha256`, the commit and the service and GPU model. A summary table lists each hypothesis, its pass rule, its number and its result. `docs/claims-ledger.md` gets a row only for a claim whose evidence is in those files. Wording follows the rule that each claim maps to a reproducible file, and code is fixed before wording is softened.

## Review amendments, 2026-12-17 (before any data)

Made by the review of the PR that introduced this file, before any tier-scaled run. Each corrects the text above; nothing loosens an existing gate, floor or preregistered check.

- HT4's test is a claim-level exact sign test, not a pair-level McNemar test (the 48 pairs of a claim are dependent). The flip-rate bar of 0.5 is unchanged.
- HT3's primary gets a stated statistic (a seed bootstrap at the family level); before, only a point rule was written, which the family level could not apply to.
- The 48-token scan is the conjunction of the 3-token check and the whole-set check; "a pass on 48 implies a pass on 3" was false and is removed.
- The `lite` arm is re-run by the new harness (the recorded S7 files have no `split_sha256` or `data_sha256`) and checked against the recorded numbers.
- No label cap is applied in the evaluation, so every arm sees the same labels.
- The cost cap reduces the seeds of every compared arm alike, and the seed rule follows.
- Candidate selection has a stated score, fold rule and tie-break.
- HT0 has a fallback if P2 fails, and an enforcement rule.
- D1, D2 and D3 recorded.

## Amendment, 2026-12-22 (HT0 settings comparison)

This change was made after the HT0 check failed on pull request 144, not before.

- **What failed.** That pull request adds the setting `learning.display`, off by default. `lumen config show --json` then lists one more row, so the settings digest differs from the stored one. The other compared outputs match.
- **What is skipped.** The settings digest leaves out the `learning.display` row while its value is unset and its source is `default`. With any other value or source, the row is part of the digest and the check fails. No other setting is newly left out.
- **Why.** The digest covers the whole list, so any new setting would change it, and stored entries may not be edited. `benchmarks/tiers/lite-reference.json` is unchanged, and every setting it was recorded with is compared as before.
- **Tests.** One test checks that the setting is off by default in the built program. Others check that a changed value or source, or any other added row, still changes the digest.
- **Approval.** The owner approved this change to the check on 2026-12-22.
