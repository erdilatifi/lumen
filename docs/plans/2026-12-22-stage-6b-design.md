# Stage 6b design: a monitor that keeps up, and recipe headroom

Design for Stage 6b, the follow-up to Stage 6 of [`2026-12-20-next-level-build.md`](2026-12-20-next-level-build.md) (step 6.2 and the PR #93 review). It has two independent parts, each with its own preregistration:

- A. Drift monitor: [`docs/prereg/2026-12-22-drift-monitor-6b.md`](../prereg/2026-12-22-drift-monitor-6b.md).
- B. Recipe headroom: [`docs/prereg/2026-12-22-recipe-headroom-6b.md`](../prereg/2026-12-22-recipe-headroom-6b.md).

A builder can follow this file without making a design choice. Every number is labelled measured (with its run id), dev-only (with its scratch seed), estimate or hypothesis.

## 1. Part A in short

**Recorded result.** The shipped monitor trails frouros CUSUM: on detection 2 wins, 13 ties and 49 losses over the 64 cells with N ≥ 50, and 2, 14 and 64 over all 80 cells (measured, run 50831079518).

**Cause.** The shipped threshold spends its lifetime false-alarm budget in the first ~100 labels, and early alarms count as misses. The unreflected wealth digs a hole before the change. CUSUM's false alarms come late and count as detections. The monitor is untuned while every rival is tuned per (p0, N). Details and evidence are in the prereg.

**Design.** Lumen-H is a reflected likelihood-ratio walk for a known p0 and an alternative m · p0, with a threshold that falls linearly from h + γ to h over a design horizon H. Its window bound is an exact, conservative dynamic program, set to at most 0.045 in [0, H). From label H on, a fresh shipped `FixedBet` at δ = 0.005 takes over. The lifetime false-alarm probability stays at most 0.05, the published guarantee. It is tuned per (p0, N) with H = N under the rivals' own tuning rule.

**Test.** H-D1: over the 64 cells with N ≥ 50, more detection wins than losses against CUSUM retuned on a larger grid, at most 8 losses, and never over budget. H-D2: delay wins at least losses. H-D3: the window bound holds on 20,000 long null streams per design. Dev-only power is 4 of 4 replications for H-D1 and 2 of 4 for H-D2.

## 2. Part B in short

- L1 on the dev shards has no headroom (measured, run 49906284941). The loss is recorded; no other shard set is tested, because they are older scores of the same claims or a test split.
- The synthetic-surface regret loss (measured, run 50831079518) has known causes in the guard and the search loop. A redesign would at best tie GP and TPE (estimate), so the loss is recorded and no retest is planned.
- Gate G-R1 reads the Stage 7b item files (PR #101) and asks whether one cut on the adapter score, fitted on half of each subset's eval labels and read on the other half, beats the recorded verdicts by more than 1.0 point in at least 3 of 11 subsets. It costs no model read. It was pushed before the Stage 7b scored run (50932636902) was dispatched; its cross-fit method was set in review while that run was in progress, before any of its output was committed or read. A fail ends recipe work on this data. A pass makes the reduced H8-L3 owned by `s7b-root-causes` worth running.

## 3. Build, part A

One PR, `feat(stats): horizon drift monitor for Stage 6b`, then one scored dispatch after review. No code comments. Nothing in `lumen-server` or `lumen-cli` uses the new type (plan rule 7).

### 3.1 Files

| File | Change |
|---|---|
| `crates/lumen-stats/src/horizon.rs` | New. `HorizonDesign` and `HorizonMonitor`, below. |
| `crates/lumen-stats/src/lib.rs` | `pub mod horizon;` and `pub use horizon::{HorizonDesign, HorizonMonitor};` |
| `crates/lumen-stats/examples/drift_monitor.rs` | New mode: first argument `horizon`, then `p0 mult gamma horizon`. It prints one JSON line with the design (`p0`, `alternative`, `gamma`, `horizon`, `h`, `window_bound`, `tail_bound`, `lifetime_bound`), then one alarm index a stdin line, as the existing mode does. The existing three-argument mode is unchanged. |
| `python/lumen_lab/capeval/drift_6b.py` | New. The Stage 6b suite: Lumen-H arm through the example binary, the extended CUSUM grid, the new seeds, the H-D1/H-D2/H-D3 rules, the lifetime simulation and the smallest-change sweep for the default. It reuses `drift_suite.streams`, `choose`, `compare`, `paired_interval`, `clopper_pearson`, `frouros` and `tuned`; nothing in `drift_suite.py` changes. A `--seeds dev|scored` switch picks tuning/evaluation/lifetime seeds 78000/78001/78002 (dev) or 2026122212/2026122211/2026122213 (scored); the evaluation seed also seeds the bootstrap. A `--smoke` switch runs tiny counts. |
| `python/tests/test_drift_6b.py` | New. Tests in 3.3. |
| `.github/workflows/drift-recipe.yml` | Add `drift6b` to the `suite` choice and matrix, building the example and running `python -m lumen_lab.capeval.drift_6b`, with a `seeds` input (default `dev`). Paths filter adds `drift_6b.py` and `horizon.rs`. |
| `benchmarks/results/drift-6b/` | After the scored run only: `drift-6b.json` and `README.md` with run id and commit. |
| `docs/book/src/statistics.md` | After the scored run only: the smallest-change row for the default Lumen-H next to the existing table, and the CUSUM comparison line updated with the 6b result, either way. |

### 3.2 `horizon.rs`

- `HorizonDesign::new(p0, mult, gamma, horizon) -> Result<Self, StatsError>`: checks 0 < p0 < 1, mult > 1, mult · p0 < 1, gamma ≥ 0, 1 ≤ horizon ≤ 100,000. It sets up = ln(m), down = ln((1 − m p0) / (1 − p0)), and bisects h on [0, 50] to tolerance 1e-4, keeping the upper end, so that `window_bound(h) ≤ 0.045`. If `window_bound(50) > 0.045` it returns `StatsError::NoConvergence`. The tail is `Design::new(p0, 3 p0, 0.005)`.
- `window_bound(h)`: integer grid states k (value k · 0.001), with integer steps U = ceil(up / 0.001) and D = ceil(down / 0.001). Both steps are rounded up, so the grid walk is never below the true walk. A probability vector over k = 0..K, with K = floor((h + gamma) / 0.001). Each step t from 0 to horizon − 1 moves mass p0 to k + U and 1 − p0 to max(0, k + D). Mass at k ≥ floor((h + gamma (1 − t / horizon)) / 0.001), including any mass moved above K, is added to the alarm total and removed. Lowering the threshold to the grid only adds alarms, so the total is an upper bound on the true alarm probability in [0, horizon).
- Fields: `h`, `window_bound`, `tail_bound` (from `lifetime_false_alarm` of the tail design), `lifetime_bound()` = window_bound + tail_bound.
- `HorizonMonitor::new(&design)`, `observe(x: bool) -> bool`: before label `horizon`, update S = max(0, S + (up or down)) and alarm if S ≥ h + gamma (1 − t / horizon), where t is the 0-based label. At label `horizon` the tail `FixedBet` starts fresh and handles the rest. Once alarmed it stays alarmed. `step()` returns the labels seen.

### 3.3 Acceptance tests

Rust, in `horizon.rs`:

1. **Brute force.** For p0 ∈ {0.05, 0.10}, mult ∈ {2, 4}, gamma ∈ {0, 2}, horizon ∈ {8, 12, 16} and h = 1.0, exact enumeration of all 2^horizon sequences with unrounded arithmetic gives P(h′), the alarm probability with every threshold lowered to h′ in place of h. Assert P(1.0) − 1e-9 ≤ `window_bound(1.0)` ≤ P(1.0 − (horizon + 1) · 0.001) + 1e-9, the 1e-9 allowing for floating-point sums. Each rounded step adds less than 0.001 and the grid threshold removes less than 0.001, so this sandwich holds by construction.
2. **Calibration.** For each (p0, N) of the suite and each grid setting with horizon = N: `window_bound ≤ 0.045`, `window_bound(h − 2e-4) > 0.045` unless h = 0, and `lifetime_bound() ≤ 0.05`.
3. **Monitor against recurrence.** On 20 fixed sequences, `observe` matches a direct recurrence of S and the threshold, label by label, including the switch at `horizon`.
4. **Tail.** An all-ones stream that starts at label `horizon` alarms at the step the shipped `FixedBet` for `Design::new(p0, 3 p0, 0.005)` alarms.
5. **Input checks.** Each invalid argument returns `StatsError`.
6. **Off by default.** A test in `crates/lumen-stats/tests/` reads the sources of `lumen-server` and `lumen-cli` and asserts that `HorizonMonitor` and `HorizonDesign` appear in neither.

Python, in `test_drift_6b.py`:

7. The scored seeds are distinct from 2026122101, 2026122102, 77001 to 77007 and 78000 to 78032.
8. The extended CUSUM grid has 132 settings and contains every Stage 6 CUSUM setting. The Lumen-H grid is mult {1.5, 2, 3, 4} × gamma {0, 1, 2, 4, 6, 8}.
9. Tuning uses `drift_suite.choose` for both arms, and no stream drawn from the tuning seed reaches any reported rate (checked by comparing the stream keys of the tuning and scoring sets).
10. The H-D1 verdict: hand-made tallies for 41/20/3 (pass), 30/24/10 (fail on losses), 20/24/20 (fail), and a Lumen-H over-budget cell (fail). H-D2: 26/12/26 passes, 25/13/26 fails.
11. The H-D3 check: a one-sided 99% Clopper-Pearson lower bound against the window bound and against 0.05, on hand-made counts.
12. A smoke run with a stub monitor writes a file with the expected keys, and its header names the prereg path and the seeds used.

A dev-only numpy prototype of this program (local scratch, not committed) met the sandwich on three settings with horizon 12 and 16, and gave h = 1.825 for (p0 0.05, m 2, γ 4, H 50), h = 3.617 for (0.05, 2, 4, 400) and h = 4.291 for (0.10, 2, 4, 400), each with a window bound between 0.0444 and 0.0450. The Rust tests are the check of record.

### 3.4 Order

1. Build and test locally: `cargo test -p lumen-stats horizon` and `pytest python/tests/test_drift_6b.py` only. Full suites run on CI.
2. **Dev check.** Dispatch `drift-recipe.yml` with `suite=drift6b`, `seeds=dev`. Commit the output under `benchmarks/results/drift-6b/dev/`, labelled dev-only in its README. It should land near replication 0 of the prereg's power table (42/18/4). If H-D1 fails on the dev seeds, stop and report: no redesign without a new dated prereg.
3. Independent review of the code and the dev output.
4. **Scored run.** One dispatch with `seeds=scored`. Commit the result, README and book update with the run id. No change after a scored number is seen.

## 4. Build, part B

Nothing to build until the Stage 7b scored run is committed. Then, in the same PR that commits that result or right after it:

| File | Change |
|---|---|
| `python/lumen_lab/recipe/gate.py` | New. `gate(items_path) -> dict`, reading the Stage 7b `items.jsonl`. For hypothesis `h2`, each seed and each subset, it builds `Claim`s from the eval items (`score` = `scores.head`, `pred` = `preds.none`, `label`, `group` 0), splits them by even and odd position in claim-index order, and for each fold takes the cut `headroom.best(other, headroom.cuts(other + fold))[1]` and the gain `headroom.at(fold, cut) − headroom.at(fold, GLOBAL_CUT)`. The cell gain is the mean of the two folds; the subset gain is the mean over seeds 0 to 4. It passes if the gain is above `MARGIN` in at least 3 of 11 subsets, and also reports the hindsight count with no bar (recipe prereg, G-R1 method). `headroom.py` is unchanged. |
| `python/lumen_lab/recipe/run.py` | A `gate` subcommand. |
| `python/tests/test_recipe_gate.py` | A hand-made two-subset item set with a known best cut per fold. The fold split by index parity. Items of `h5` ignored. A fold with one class gives gain 0. The rule at 2, 3 and 4 passing subsets. A check that it reads no file other than the items file. |
| `benchmarks/results/recipe/gate-6b.json` | The result, with the Stage 7b run id it read. |

## 5. Overlap with `s7b-root-causes`

- **H8.** H8 and the reduced H8-L3 belong to `s7b-root-causes` (its O4). G-R1 only decides whether that run is worth its compute; it does not test H8.
- **H6.** The s7b note traces H6 to label starvation (about 6 audit labels per 300 claims against about 10 needed) and hands its retest to Stage 6b. No monitor can fix that. At 15 labels no Stage 6 monitor reached detection 0.9 at base 0.10 (best 0.576, CUSUM), and the shipped monitor's smallest detectable change was none on the ladder at base 0.10 and 0.55 at base 0.05 (measured, run 50831079518). Lumen-H gains its edge at N ≥ 50 (dev-only). H6 needs more audit labels per run, and that changes the published audit rule (10 a day plus a 2% audit), so it is an owner decision. A Lumen-H retest of H6 is not preregistered here. If the owner raises the audit rate, the s7b retest should use per-run audit label counts and delay in labels, as its note asks.
- The drift-monitor code is Stage 6b's. s7b changes none of it.

## 6. Owner decisions

1. Whether to adopt a design horizon in the product if H-D1 passes. The default would be H = 400, m = 2, γ = 4, with a review of the switch (plan rule 7).
2. Whether to credit only alarms within a delay window, or to match false-alarm timing, in a later drift metric. This is not used here; the Stage 6 metric is kept.
3. Whether to raise the audit rate so H6 can be retested.
4. Whether to reopen the loosening path (design 5.8), the only route to L1 headroom.
5. A free-quota compute plan for the reduced H8-L3 if G-R1 passes (shared with s7b's O4).

## 7. Leftovers and owners

| Item | Owner |
|---|---|
| Build and dev check for part A | Stage 6b builder (build brief in the orchestrator's note `stage-6b.md`) |
| Scored part A run and book update | Stage 6b builder, after review |
| G-R1 | Stage 6b builder, after the Stage 7b scored run (PR #101) is committed |
| Reduced H8-L3 | `s7b-root-causes` (O4) |
| H6 retest | Owner decision 3, then `s7b-root-causes` |
| H-D tuning-seed flaw (`2026-12-22-capability-eval-addendum-7.md`) | Disclosed only. Any later H-D run first needs an addendum fixing separate tuning seeds |
| Committing the development simulation scripts | Not planned: the dev check in 3.4 reproduces their result through the real code on the same development seeds |
