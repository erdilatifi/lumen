# Capability evaluation, addendum 4

Dated 2026-12-20. Written after most shards of the scored run 50629629329 (workflow commit 6a5323b, which its result files record; harness code and evaluated commit f232662, the `ref` its jobs checked out) had finished, and before any rerun. Results files of that run already existed at that time: every conformance and comparison job had ended with success and uploaded its files, except `hhem` and `setfit`, which had failed, and `minicheck-roberta`, which was still running; the combining and verdict jobs had not started. The review of PR #85 that this addendum answers attributed a 1.67 GB stage peak of training to three Lumen modes of that run, without recording where the figure came from; the source is not known. The same figure ("export 1.67 GB", one stage) is in `benchmarks/results/adapter/README.md` from the study of 2026-12-16. No later review opened the result files of that run, and no accuracy, floor, margin, comparison or verdict value was read; none influenced the rules below. They follow from the exit codes of two jobs, from a probe that scores nothing, and from a review of the harness code.

This addendum changes how a run that passes the memory cap is recorded. It adds one outcome, `not run (budget)`, to the conformance checks, where it never replaces a reported `fail` (D3). It changes no hypothesis, endpoint, data, rival, configuration, grid, seed, metric, margin, threshold, statistic, selection rule, pass rule or safety rule, and the cap stays 5,800 MB, no swap and 4 CPUs.

## D1. The defect

`benchmarks/capeval/capped.sh` runs each job in a systemd scope with the memory cap. When the kernel kills one process of a scope for memory, systemd's default `OOMPolicy=stop` stops the whole scope and sends SIGTERM to every process left. One child over the cap therefore also ended the harness, with exit code 143, before it could write a result.

- **Proven:** the mechanism. A probe under the unchanged `capped.sh`, whose child allocates 7 GiB, ended with exit 143 and no line from the parent (run 50648497997, job 156284439597). With the fix below the parent sees its child end with -9 and exits 0 (run 50648932927, job 156285821287).
- **Most likely, not proven:** that this ended the `hhem` and `setfit` shards of run 50629629329. Both ended with exit 143 in the rival stage with 0 items done. Their logs hold no kernel or journal line and do not name a killed process.

## D2. The fix

The scope now runs with `OOMPolicy=continue`: the kernel still kills the process that passes the cap, and the rest of the job goes on. `capped.sh` prints the scope's memory peak and OOM kills when it ends.

This fix alone would have been unfair. Lumen trains in a child process of its own. With the harness alive, an OOM-killed training would have read as an ordinary training error, and Lumen would have been scored with its next mode or with the shipped checker, where a rival over the cap is "not run". D3 closes that gap.

## D3. One failure rule for Lumen and for rivals

A run that loses a process to the memory cap is `not run (budget)`. The harness reads the scope's `oom_kill` count (`memory.events`) before and after each run, so a kill is seen even when the killed process is a child of a child, when the exit code is an ordinary 1, or when the run goes on and reports a result. Where the count is not read, the exit code is used instead: a child that ends with SIGKILL (-9 or 137), or with an exit code other than 0 and an out-of-memory message (`MemoryError`, `bad_alloc`, `out of memory`, `cannot allocate memory`), counts as killed. The count is read around each rival run, each Lumen training, each Lumen shard, the Lumen server and each conformance step. The exit code alone is used for Lumen's commands in the other comparisons (labels, calibration, drift, rerank, recipe), for the base download and for Optuna's optimiser; these start no children of their own, so a kill they hide cannot be missed by the exit code, and recipe folds run side by side, so the shared count cannot say whose child died. `provenance.oom_kills` in a result file is the count of the whole scope, so `drift.json` also counts kills from the calibration part of its job. An error with no OOM kill and no such message stays an ordinary error. A job under the cap that cannot read the count stops instead of guessing.

- **Lumen's adapter shards and the shipped checker's shard (H-G, H-J).** An OOM kill anywhere in the shard (simulation, download, training, export, gates, scoring) makes the shard `not run (budget)`, and H-G and H-J are then `not run (budget)`, whatever the other shards hold. This is the rule addendum 2, B4 sets for a missing Lumen shard. Lumen never falls back to another mode or to the shipped checker after an OOM kill. After an ordinary training error the next mode is tried, as before.
- **Lumen in the other comparisons.** If a Lumen command, the Lumen server or the harness's own worker process is OOM-killed, the comparison is `not run (budget)`.
- **Rivals.** The same holds for a rival whose own worker processes are killed (Crowd-Kit and GPTCache run in pools), for Optuna's optimiser, and for the probe that tells whether Venn-Abers is installed. These were recorded as `error` or `install`. An optimiser that dies while the harness writes to it no longer ends the job, so the H-I file is kept.
- **Conformance checks.** A step that loses a process to the cap and reported `pass` or `not checkable` is `not run (budget)`; what it reported stays in its detail, and the verdict lists the step under its findings. Such a check is never a pass and its capability is not counted as reached. A step that reported `fail` stays `fail`, with the kill added to its detail: a kill never turns a failure of Lumen into "Not measurable here". The one exception is a `cargo` step whose output shows that the compiler or the test binary itself was killed (cargo's `process didn't exit successfully ... (signal: 9` line), so no test result was reported; it says nothing about Lumen and is `not run (budget)`. Output of any other step is never read for this. A fail in another step of the same check still makes the check a fail. This covers the shipped checker in C15's trigger scan, which read as "not checkable". C14: if the adapter job stopped because a Lumen **training** was killed at the cap, the rule "peak RSS of training at most 2,000 MB" is broken and the step is `fail`; any other budget reason (a timeout, a missing shard, a kill outside training) leaves it `not run (budget)`.

The rule can remove results and can add a conformance `fail` for a killed Lumen training (C14); it never removes a reported `fail`, and it cannot give Lumen or a rival a score it did not have. Removing a rival can change which rival is the best one; that follows from "Rival tuning budget" in the preregistration and is not new. In run 50629629329 an OOM kill would have ended its job, so no shard that succeeded there had one.

## D4. Correction to addendum 2

Addendum 2 says that `compare (adapter)` of run 50022315527 "was killed at its 330-minute timeout (exit 143)". That is not what the job record shows. Job 154201076092 started at 09:40:57 UTC and its step failed with exit 143 at 15:09:59, about 329 minutes after the start and about a minute before the limit. GitHub records it as failed; the two jobs of that run that did reach their limit are recorded as cancelled. An OOM stop of the kind in D1 is plausible and not proven. Addendum 2 is left as written. Its job layout and its budgets do not depend on the cause and stay.

## D5. The rerun

- This rerun goes beyond the stopping rule. The preregistration (2026-12-16, line 141) allows a rerun only for a harness defect found by a failing harness self-check (S-1 to S-7, `docs/eval/capability-plan.md`, 2.4). This defect was found by two jobs that ended with exit 143; no self-check failed. A rerun is still right: the defect is in the harness, it can hit a rival and Lumen alike, no outcome of the first run was used to choose it, and the first run's files are kept. It is a deviation, and it is recorded here as one. The `cap` job of `capeval-linux` now checks this defect on every run; that check is not one of S-1 to S-7.
- The reviewed fix and this addendum are merged to `main` before any rerun.
- The rerun is one new dispatch of the whole `capeval-linux` workflow at that merge commit. Every job runs again, not only the two that failed. No file of run 50629629329 is mixed with files of the rerun.
- The files of run 50629629329 are kept. Where results are committed, each of its files is kept beside the new one with the suffix `-first` (for example `labels-first.json`). The verdict reads no file with that suffix.
- `gh run rerun` is not used: it would run the old commit.
- A rival or a Lumen mode that passes the cap again is `not run (budget)`. That is its result, and it is not a reason for another rerun.

## D6. Corrections before merge

Dated 2026-12-20, made in the pull request that adds this addendum, after its final review and before any merge or rerun. Each line below was wrong or missing in the first text, which is replaced above.

- The harness commit of run 50629629329 was f232662, as the jobs' `ref` shows; 6a5323b is the workflow commit its result files record.
- "No result value of that run was read" could not be shown: the earlier review had attributed a 1.67 GB stage peak to that run and recorded no source. The text now says the source is not known, that the same figure is in `benchmarks/results/adapter/README.md`, and that no later review opened the result files. A first correction of this line (same day) said the figure came from the result files; that was not shown either and is withdrawn here.
- The rerun is outside the stopping rule's one reason; D5 now says so and why it is still right.
- "No pass rule changes" and "the rule can only remove results" ignored the new outcome in the conformance checks; D3 now states it, and that it never replaces a `fail`.
- A killed `cargo` step is recognised inside the step by cargo's own line, not by text in any step's output.
- D3 claimed the exit code and the count were used everywhere alike; it now says where each is used.
- No hypothesis, endpoint, data, rival, configuration, grid, seed, metric, margin, threshold, statistic, selection rule or the cap changes.
