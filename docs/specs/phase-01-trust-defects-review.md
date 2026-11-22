# Phase 1 spec review record

## Goldfish pass 1 (draft 1): 6/10

Every finding was checked against the source before it was resolved.

| # | Issue | Resolution in draft 2 |
| --- | --- | --- |
| 1 | `Error` is followed by `Done` (answer.rs about 471), so a cut answer can look finished | Accepted. `AnswerStatus::Failed`; the first `Error` is terminal on every surface; `final_answer` returns `Result` with `FinalError` |
| 2 | The proposed tests could fail on the old code only because they did not compile | Accepted. Mock `reply` and `cut_after` build the cases; R7 and criterion 2 require assertion failures |
| 3 | The web still renders the raw draft under the abstain banner | Accepted. Display by status; the draft sits behind an "unverified" control (§4.7) |
| 4 | `incomplete` was not defined for `phaseOf` and the other status consumers | Accepted. A new `interrupted` phase; every consumer is listed |
| 5 | The MCP prefix and the withheld count were ambiguous | Accepted. A fixed prefix text; the count only when the status is `verified` |
| 6 | Status was not persisted, so replay could not know it | Accepted. Migration 0007, `TraceRecord.status`, a replay fallback for old rows |
| 7 | The latency figure also appears in README:262 and limits.md:9 | Accepted. All three cite one idle-machine run; the M22 devlog stays as history |
| 8 | `stream.chain(done)` always appends `[DONE]`; long buffering can time out | Accepted. An error chunk with no `[DONE]`; a 15 s keep-alive; the stream/non-stream asymmetry is stated |
| 9 | The "empty verified text" open item | Accepted with a different fix. It cannot happen (none_supported abstains first); a unit test pins it |
| 10 | CLI stdout/stderr split and exit codes were unspecified | Accepted. Progress on stderr, a pure `render`, exit 0/2/1 |
| 11 | The breaking-change list was incomplete | Accepted. MCP text, `Done.status`, `AskState`, the CLI exit codes |

None were rejected.

## Goldfish pass 2 (draft 2): 6/10

| # | Issue | Resolution in draft 3 |
| --- | --- | --- |
| 1 | A malformed chunk is skipped (`wire.rs` 131), so the planned failure could never happen; a body cut without `[DONE]` reads as complete | Accepted. Mock `fail_after` sends an error object; `drop_after` cuts the body; a missing end marker becomes an error (R10) |
| 2 | Partial text is cached after a failure and replayed as clean; shared engines make test comparisons hit the cache | Accepted. No `remember` after failure; one engine and question per case; a repeat test |
| 3 | Wrong web paths; `observatory.tsx` does not read the status; the compiler does not catch `status ===` checks | Accepted. Paths fixed, the observatory plan dropped, a grep checklist added |
| 4 | Provenance, promote and the lab graders use the draft | Accepted. `shown_answer` is persisted; provenance and promote use it; a shared `shown_answer` in the lab; past figures relabelled (R11) |
| 5 | Old traces and replays would all show "not checked" | Accepted with a different fix. Abstained rows are backfilled, the rest read "recorded before status was stored", and the replay recordings are regenerated |
| 6 | Claim offsets refer to the draft | Accepted. The verified view is built from the supported claims; the annotated draft stays behind the unverified control |
| 7 | Draft on stderr leaks into logs | Accepted. Status line by default, draft only with `--stream`; `--json` codes specified; `ask` returns its code |
| 8 | "Error anywhere" vs `Done` with no message; other error paths | Accepted. `Done.error`; no verify after failure; the other paths stated |
| 9 | §8 overstated MCP and non-stream changes | Accepted. Reworded |
| 10 | Fragile tests | Accepted. Verdict preconditions, raw-body check, helper plumbing, keep-alive and migration tests |
| 11 | Failed runs leave the lab's answered set | Accepted. Stated and pinned |
| 12 | `concepts.md` line 61 | Accepted |

## Goldfish pass 3 (draft 3): 6/10

This was the last pass under the three-pass cap. Elephant checked each finding against the source and resolved it in draft 4, which is final.

| # | Issue | Resolution in draft 4 |
| --- | --- | --- |
| 1 | Gemini has no end signal; a token-limit stop and a final unterminated line are missed | Accepted. An end-signal table per wire kind; a token-limit stop is an error; the last line is parsed; `finish_reason: stop` covers servers without `[DONE]` |
| 2 | The verifier-load error runs inside the spawned task, so the run still reaches `Done` | Accepted. A shared failure slot routes it to `Failed`; the extractive fallback is stated as not an error |
| 3 | Provisional text unmarked on OpenAI and CLI stdout | Accepted. The MCP prefix is used in-band on both |
| 4 | Offline recompute is impossible (no claim spans); regenerating sheets risks human labels | Accepted. Recompute and regeneration dropped; figures relabelled; the regrade and the sheet decision are owner items; the sheet tool refuses to overwrite non-empty labels |
| 5 | Refusing abstained and pre-0007 traces removes `unanswerable` promotion | Accepted. Only `failed` is refused |
| 6 | Building the verified view from claims loses the partial note | Accepted. Render `verified_answer`; claims only on the draft view |
| 7 | Missing consumers: `claimaudit.py`, `audit.py`, `meta.rs` SQL, `main.rs:481` | Accepted. Added to §1, §4.8 and §5 |
| 8 | The latency defect was described wrongly | Accepted. Reworded as a mix of runs; re-measured as planned |
| 9 | Partly-unsupported case may be abstained by calibration | Accepted. Two supported sentences and one fabricated sentence, with verdict preconditions |
| 10 | Scope: replay re-export, `--stream` | Accepted. Both cut. The "first `Error` is terminal" rule stays, because it matches the non-stream 502 |
