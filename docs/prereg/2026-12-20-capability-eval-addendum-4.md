# Capability evaluation, addendum 4

Dated 2026-12-20. Written after most shards of the scored run 50629629329 (harness commit 6a5323b, evaluated commit f232662) had finished, and before any rerun. Results files of that run already existed at that time: every conformance and comparison job had ended with success and uploaded its files, except `hhem` and `setfit`, which had failed, and `minicheck-roberta`, which was still running; the combining and verdict jobs had not started. No result value of that run was read to write this addendum, and none influenced the rules below. They follow from the exit codes of two jobs, from a probe that scores nothing, and from a review of the harness code.

This addendum changes how a run that passes the memory cap is recorded. It changes no hypothesis, endpoint, data, rival, configuration, grid, seed, metric, margin, threshold, statistic, selection rule, pass rule or safety rule, and the cap stays 5,800 MB, no swap and 4 CPUs.

## D1. The defect

`benchmarks/capeval/capped.sh` runs each job in a systemd scope with the memory cap. When the kernel kills one process of a scope for memory, systemd's default `OOMPolicy=stop` stops the whole scope and sends SIGTERM to every process left. One child over the cap therefore also ended the harness, with exit code 143, before it could write a result.

- **Proven:** the mechanism. A probe under the unchanged `capped.sh`, whose child allocates 7 GiB, ended with exit 143 and no line from the parent (run 50648497997, job 156284439597). With the fix below the parent sees its child end with -9 and exits 0 (run 50648932927, job 156285821287).
- **Most likely, not proven:** that this ended the `hhem` and `setfit` shards of run 50629629329. Both ended with exit 143 in the rival stage with 0 items done. Their logs hold no kernel or journal line and do not name a killed process.

## D2. The fix

The scope now runs with `OOMPolicy=continue`: the kernel still kills the process that passes the cap, and the rest of the job goes on. `capped.sh` prints the scope's memory peak and OOM kills when it ends.

This fix alone would have been unfair. Lumen trains in a child process of its own. With the harness alive, an OOM-killed training would have read as an ordinary training error, and Lumen would have been scored with its next mode or with the shipped checker, where a rival over the cap is "not run". D3 closes that gap.

## D3. One failure rule for Lumen and for rivals

A run that loses a process to the memory cap is `not run (budget)`. The harness reads the scope's `oom_kill` count (`memory.events`) before and after each run, so a kill is seen even when the killed process is a child of a child, when the exit code is an ordinary 1, or when the run goes on and reports a result. A direct child that ends with SIGKILL, and a child that ends with an out-of-memory error, count as well. An error with no OOM kill stays an ordinary error. A job under the cap that cannot read the count stops instead of guessing.

- **Lumen's adapter shards and the shipped checker's shard (H-G, H-J).** An OOM kill anywhere in the shard (simulation, download, training, export, gates, scoring) makes the shard `not run (budget)`, and H-G and H-J are then `not run (budget)`, whatever the other shards hold. This is the rule addendum 2, B4 sets for a missing Lumen shard. Lumen never falls back to another mode or to the shipped checker after an OOM kill. After an ordinary training error the next mode is tried, as before.
- **Lumen in the other comparisons.** If a Lumen command, the Lumen server or the harness's own worker process is OOM-killed, the comparison is `not run (budget)`.
- **Rivals.** The same holds for a rival whose own worker processes are killed (Crowd-Kit and GPTCache run in pools), for Optuna's optimiser, and for the probe that tells whether Venn-Abers is installed. These were recorded as `error` or `install`. An optimiser that dies while the harness writes to it no longer ends the job, so the H-I file is kept.
- **Conformance checks.** A step that loses a process to the cap is `not run (budget)`, whatever else it reported; what it reported stays in its detail, and the verdict lists the step under its findings. Such a check is never a pass and its capability is not counted as reached. A fail in another step of the same check still makes the check a fail. This covers the shipped checker in C15's trigger scan, which read as "not checkable", and C14 when the adapter comparison is `not run (budget)`.

The rule can only remove results. It cannot give Lumen or a rival a score it did not have. Removing a rival can change which rival is the best one; that follows from "Rival tuning budget" in the preregistration and is not new. In run 50629629329 an OOM kill would have ended its job, so no shard that succeeded there had one.

## D4. Correction to addendum 2

Addendum 2 says that `compare (adapter)` of run 50022315527 "was killed at its 330-minute timeout (exit 143)". That is not what the job record shows. Job 154201076092 started at 09:40:57 UTC and its step failed with exit 143 at 15:09:59, about 329 minutes after the start and about a minute before the limit. GitHub records it as failed; the two jobs of that run that did reach their limit are recorded as cancelled. An OOM stop of the kind in D1 is plausible and not proven. Addendum 2 is left as written. Its job layout and its budgets do not depend on the cause and stay.

## D5. The rerun

- The reviewed fix and this addendum are merged to `main` before any rerun.
- The rerun is one new dispatch of the whole `capeval-linux` workflow at that merge commit. Every job runs again, not only the two that failed. No file of run 50629629329 is mixed with files of the rerun.
- The files of run 50629629329 are kept. Where results are committed, each of its files is kept beside the new one with the suffix `-first` (for example `labels-first.json`). The verdict reads no file with that suffix.
- `gh run rerun` is not used: it would run the old commit.
- A rival or a Lumen mode that passes the cap again is `not run (budget)`. That is its result, and it is not a reason for another rerun.
