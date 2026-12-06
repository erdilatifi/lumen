# Phase 1 specification: trust defects

Status: final (draft 4), after Goldfish passes 1–3 (`phase-01-trust-defects-review.md`); the pass cap is reached. Roadmap: `docs/strategy/roadmap.md` revision 4, Phase 1.

## 1. Problem

Lumen's promise is that a shown sentence has been checked against its evidence. Five places break it today.

1. **OpenAI-compatible stream.** `crates/lumen-server/src/api/openai.rs` forwards every generator `Token` as a content delta, and verification runs afterwards. A sentence the verifier rejects has already reached the client. On an abstain the client has already received the whole unchecked draft. The stream always ends with `[DONE]` (`stream.chain(done)`), even when the engine failed.
2. **A failed generation can end as a normal answer.** In `crates/lumen-server/src/answer.rs` (about lines 465–474), a provider error mid-generation sends `Error`, then flushes and verifies the partial text and still sends `Done` through `finish()`. A truncated answer can arrive as a complete one.
3. **Web app.**
   - `web/src/lib/use-ask.ts` sets `answer: event.answer || state.answer` on `done`. That is the raw draft. `screens/ask.tsx` renders it even under the "Not answered" banner.
   - A stream that ends without `done` becomes `done` (about line 72).
   - A `done` after an `error` overwrites the error.
4. **CLI.** `crates/lumen-cli/src/main.rs` `ask()` prints draft tokens to stdout and the abstain notice to stderr. A script reading stdout gets the unchecked draft. An `Error` still exits 0.
5. **No surface states whether verification ran.** With `verify` off or `verify.strict = false`, `verified_answer` can still be `Some` (a partial note built from the raw answer). `verified_answer.is_some()` therefore does not mean "verified".
6. **A truncated answer can pass as complete.**
   - The provider client (`lumen-llm/src/client.rs` about 324–336) ends the token stream cleanly when the body ends without its end marker, so a cut connection looks like a finished answer.
     - Gemini has no end condition in `wire.rs` at all.
     - A final line with no trailing newline is never parsed.
     - A cut at the token limit (`finish_reason: "length"` and its equivalents) is also accepted as complete.
   - A verifier-load error inside the spawned verify task (`answer.rs` about 384) sends `Error`, but the run still reaches `finish()`. Under strict it abstains for the wrong reason; otherwise the unchecked text is saved as a normal answer.
   - After a failure, `answer.rs` (about 481) still caches the partial text with `llm.remember`, and a cache hit (`client.rs` about 295) replays it as a clean generation.
7. **The draft leaks through exports and the lab.**
   - Provenance export (`provenance.rs:155`) and promote-to-eval (`routes.rs:1254`) use `trace.answer`, the draft.
   - The lab grades the draft, not the shown text: `stage2.py:50`, `selective.py:90`, `cli.py:673–706`, `claimaudit.py` (about 65, 126, 143), `audit.py:103` and the audit sheets built from them. Ledger row 5 and the blind audit sheets (`benchmarks/audit/2026-11-20-blind-answer-audit/`) were built this way. Under strict verification the draft contains the shown text plus the withheld sentences, so these figures grade more text than a reader saw.

Documentation defects of the same kind:
- Ledger row 14, README line 262 and `docs/book/src/limits.md` line 9 quote "109 ms p50 and 1.9 s p95". That pairs figures from different runs: the 109 ms p50 is the idle M4 figure (`m22-verifier-human-adjudicated.md:16`), while the 1.9 s p95 matches the earlier six-premise or busy-machine runs. ADR 0012 gives 139–180 ms p50 and 0.56–0.81 s p95 after the three-premise change. `docs/devlog/M22.md` is a dated record and stays as written.
- README line 29 (swap guard), line 30 (conformal threshold label type), line 108 (poisoned documents) and the release wording near line 255 overstate the evidence (audit F). Line numbers are checked again before editing.

## 2. Requirements

- **R1.** After an answer finishes, no surface shows text as the answer unless it is one of:
  - the verified text
  - the abstain message
  - text explicitly marked provisional

  Draft or withheld text may be shown only behind an explicit control labelled unverified.
- **R2.** Every finished answer carries one status: `verified`, `provisional`, `abstained` or `failed`.
- **R3.** For the same request, the OpenAI stream and non-stream responses carry the same final content.

  The exception is engine failure. Non-stream answers HTTP 502 with the existing problem response. The stream sends an in-band OpenAI error object, because an SSE body cannot be `application/problem+json`.
- **R4.** A failed or cut run is never presented as finished, on any surface.
- **R5.** The CLI writes only final text to stdout. Exit codes:
  - 0: answered, either verified or provisional
  - 1: failed, or the stream ended without `Done`
  - 2: abstained
- **R6.** Every behaviour change is listed in §8, the changelog and the docs.
- **R7.** Each surface has a behavioural regression test, on a constructed abstained answer and on a constructed partly unsupported answer.
  - Each test runs against the old code and fails there on its assertion, not on compilation.
  - Tests that fail only because a new symbol is missing do not count toward this requirement.
- **R8.** The latency figure is reconciled everywhere it appears, from one idle-machine run recorded as measured.
- **R9.** The README claims are corrected without depending on later phases.
- **R10.** A generation is never cached and never reported as complete if it:
  - fails
  - ends without its wire kind's end signal
  - stops at the token limit
  - or its verification failed to run
- **R11.** Every place that exports, promotes or grades an answer uses the shown text and its status.
  - Past lab figures graded on drafts are relabelled "graded on drafts" in the ledger.
  - Their regrade is on the owner list. The stored rows have no claim spans (`stage2.py:46–59`), so the shown text cannot be recomputed offline.
  - Human label files are never rewritten.

Out of scope:
- per-sentence progressive streaming
- `lumen verify` exit codes (Phase 2)
- any change to verdicts or thresholds

## 3. Current architecture (checked against the source)

- **`lumen-core/src/events.rs`**:
  - `QueryEvent::Done` has the fields `trace_id`, `answer`, `verified_answer`, `abstained`, `confidence`, `coverage`, `relevance`, `generator`, `timings`, `support`, `completeness`, `reader` and `dropped`.
  - `Error { message }` exists.
- **`lumen-server/src/answer.rs`**:
  - `verify = req.verify.unwrap_or(pipeline.verify.enabled)` (176).
  - `strict = verify && pipeline.verify.strict` (503). `strict` defaults to true (`lumen-core/src/config.rs:196`).
  - Abstain branches (517–590) include `none_supported` under strict (543).
  - `verified_answer` is computed at 591, and a partial note is added on `Partial` completeness even when the run is not strict.
  - The retrieval-stage abstain (about 285) finishes with an empty answer.
  - `finish()` (691) saves `trace.answer` and sends `Done`.
- **`lumen-store/src/records.rs`**: `TraceRecord` has `answer` and `abstained` but no status. Traces live in the `traces` table (`migrations/sqlite/0001_init.sql:57`). The latest migration is `0006_access.sql`.
- **`lumen-server/src/api/openai.rs`**:
  - The stream ends with `stream.chain(done)`.
  - The non-stream path returns 502 on `Error`.
  - `sources_footer` builds the footer.
- **`lumen-server/src/mcp.rs`**: shows `verified.unwrap_or(answer)` and "Not found: … (confidence ..)" on abstain. It counts withheld sentences when `verified` is `Some`.
- **`lumen-server/src/mock.rs`**:
  - The reply is `extractive_answer(question, sources)`, so every sentence is supported.
  - `fail_every` returns 503 before any token.
  - The stream always completes.
- **CLI** `ask()`:
  - Tokens go to stdout and claims to stderr.
  - `fallback_hint` goes to stderr.
  - `--json` dumps the events.
  - A 50 ms sleep precedes return.
- **Web**:
  - `use-ask.ts` reducer statuses are `idle | retrieving | streaming | done | error`.
  - Status consumers:
    - `lib/pipeline.ts` `phaseOf`
    - `screens/ask.tsx` (146, 159, 270, 345)
    - `components/corpus-field.tsx`
  - `api/backend.ts` (about 278) builds a `done` event for replayed traces.
  - `lib/verified.ts` computes `verifiedText` and `withheldCount`.
  - The OpenAPI artefacts (`web/src/api/openapi.json`, `schema.d.ts`) are generated.
- **Python**: `python/lumen_lab/trust.py:90` scores `verified_answer or answer` as the shown text.
- **Docs**: `docs/book/src/api.md` line 57 (the done payload) and line 62 (streaming cannot take back a sentence).

## 4. Proposed design

### 4.1 One status, computed once

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus { Verified, #[default] Provisional, Abstained, Failed }
```

`Done` gains `#[serde(default)] status: AnswerStatus` and `#[serde(default)] error: Option<String>`. Old events without the field read as `provisional`, which never claims a check that did not happen.

`answer.rs` records the generation error (`failed`) and sets the status once:
- generation failed → `Failed`. `error` carries the message, `verified_answer` is `None`, and verification is skipped for that run.
- abstained → `Abstained`
- strict → `Verified`
- otherwise → `Provisional`

The retrieval-stage abstain sets `Abstained`. `Done` is still sent after a generation failure, so the trace is saved, but every consumer treats the first `Error` as terminal (§4.2).

**Verifier failure.** A verifier-load error in the spawned verify task (`answer.rs` about 384) is written to a shared failure slot, which the main flow reads before `finish()`. The run then takes the same path as a generation failure: `Failed`, with `error` set.

**Other paths.**
- The run-level error (`answer.rs` about 144) ends with no `Done` and no trace, as today. Through `final_answer` it reads as `Failed`.
- A provider failure before the first token falls back to the extractive answer (`answer.rs` about 321–335). That is not an error: the answer is verified as usual, and `generator` already names the fallback.

**No caching of failures.** `llm.remember` runs only when generation finished without error.

**End of stream.** `wire.rs` gains an end signal for every kind:

| Kind | Complete | Token limit |
| --- | --- | --- |
| OpenAI, Azure | `[DONE]`, or a choice with `finish_reason` `stop` | `finish_reason: "length"` |
| Anthropic | `message_stop` | `stop_reason: "max_tokens"` |
| Gemini | `candidates[0].finishReason` `STOP` | `MAX_TOKENS` |
| Ollama | `done: true` | `done_reason: "length"` |

`client.rs` also parses a final line that has no trailing newline. A body that ends with no complete signal is `Error::Upstream("stream ended before completion")`. A token-limit stop is `Error::Upstream("answer cut at the token limit")`. Accepting `finish_reason: stop` covers OpenAI-compatible servers that omit `[DONE]`. Each kind has a test for each case.

### 4.2 One function for the final text

In `lumen-core`:

```rust
pub struct FinalAnswer { pub text: String, pub status: AnswerStatus }

#[derive(Debug, thiserror::Error)]
pub enum FinalError {
    #[error("generation failed: {0}")] Failed(String),
    #[error("the answer stream ended before it finished")] Incomplete,
}

pub fn final_answer(events: &[QueryEvent]) -> Result<FinalAnswer, FinalError>
```

- An `Error` event anywhere gives `Failed(message)`. Events after it are ignored.
- No `Done` gives `Incomplete`.
- `Done` with `Failed` gives `Failed(error)`.
- `Abstained` gives the message of the last `Abstain` event. A fixed "No answer: the evidence was too weak." is used only if no `Abstain` event exists.
- `Verified` gives `verified_answer`. It is `Some` by construction, because strict runs with no supported sentence abstain first (answer.rs 543) and `verified_text` keeps only supported sentences. A unit test on `verified_text` pins this.
- `Provisional` gives `verified_answer.unwrap_or(answer)`, which keeps the partial note.

Surfaces read the confidence and coverage from `Done` directly, so `FinalAnswer` carries only what every surface needs.

### 4.3 Persisted status

Migration `0007_answer_status.sql`:
- Adds two nullable columns to `traces`: `status` and `shown_answer`, the text `final_answer` produced.
- Backfills `status = 'abstained'` where `abstained = 1`.
- Leaves other old rows `NULL`, because a past run's strictness cannot be proved.

`TraceRecord` and `TraceSummary` gain `status: Option<AnswerStatus>`, and `TraceRecord` gains `shown_answer: Option<String>`. `finish()` stores both.

A `NULL` status is shown as "recorded before status was stored", not as "provisional". Replay recordings that carry no status get the same label. They are not regenerated in this phase.

**Exports and promotion use the shown text.**
- Provenance export (`provenance.rs`) writes `shown_answer` and `status`. The draft goes only under a separate `lumen:draft` key.
- Promote-to-eval (`routes.rs` about 1254):
  - It keeps mapping abstained traces to `unanswerable`.
  - Answered traces use `shown_answer`, falling back to `answer` for pre-0007 rows. Those rows keep today's behaviour.
  - Only `failed` traces are refused, with a problem response that names the reason.

### 4.4 OpenAI-compatible API

- **Stream:**
  - The role chunk is sent at once. Events are then buffered, and `Sse::keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))` keeps proxies from closing the connection.
  - On `Done`, `final_answer` runs over the buffer:
    - `Ok`: one content chunk with the text plus the sources footer (a provisional answer starts with the same prefix as MCP, §4.5), then a chunk with `finish_reason: "stop"` and a `lumen` object `{ trace_id, status, abstained, confidence, coverage }`, then `[DONE]`.
    - `Err`: one chunk `{"error": {"message", "type": "server_error"}}`, and the stream closes without `[DONE]`.
  - An `Error` event ends the stream the same way at once.
  - If the event channel closes with no `Done` and no `Error`, the stream also sends the error chunk.
  - `stream.chain(done)` is removed.
- **Non-stream:** the content follows `final_answer`, with the provisional prefix. The `lumen` object adds `status`. A `Failed` run returns the existing 502 problem response, as `Error` does today.

### 4.5 MCP

- `ask_knowledge` takes its text from `final_answer`.
- The prefix "Unverified draft: unsupported sentences are not removed." goes before a provisional answer. It goes in the text, because many MCP clients show only text.
- An abstain shows "Not found: {message} (confidence …)", which keeps today's form.
- A failure returns a tool error.
- Structured content adds `status`.
- `withheld_sentences` is computed only when the status is `verified`.

### 4.6 CLI

- **Progress.** stderr shows one status line that updates in place on a terminal: "searching", then "drafting", then "checking". No draft text is shown, so logs never hold unchecked text.
- **Return value.** `ask` returns the exit code to `main`, which calls `std::process::exit`. Tests call `render` and `ask` without exiting.
- **`--json`.** Prints every event as today and uses the same exit codes.
- **`render(events) -> Rendered { stdout, stderr, code }`** is a pure function, called once the stream ends:
  - verified: the text goes to stdout; the code is 0.
  - provisional: the MCP prefix line, then the text, goes to stdout; the code is 0.
  - abstained: "Not answered: {message}" goes to stdout and the existing notice to stderr; the code is 2.
  - failed or incomplete: the error goes to stderr; the code is 1.
- `fallback_hint` stays on stderr, and the 50 ms sleep stays.

### 4.7 Web

- **Reducer:**
  - `error` is terminal: later events are ignored.
  - `done` sets `answer` from `final_answer` semantics, implemented in TypeScript in `lib/final-answer.ts` with the same rules and tests.
  - A stream that ends without `done`, from `retrieving` or `streaming`, becomes `incomplete`.
- **`phaseOf`:** `incomplete` maps to a new phase, `interrupted`.
  - `components/corpus-field.tsx` has `PHASE_LABEL: Record<Phase, …>`, so the compiler forces its entry.
  - The `status ===` checks in `screens/ask.tsx` (about 146, 159, 270 and 345) are not checked by the compiler. They are found by the grep `status ===|status !==|\.status\b` over `web/src` and recorded in the devlog with how each was handled.
  - `screens/observatory.tsx` does not read `AskState` and is not touched.
- **While streaming:** the draft is shown under a "Draft, checking…" label.
- **Display by status:**
  - `verified`: `verified_answer` as plain text with its citations, including any partial note. No draft offsets are used on it. Withheld sentences sit behind a "Show N withheld sentences (unverified)" control, which opens the existing annotated draft view with inline verdict marks. That view's `start`/`end` offsets refer to the draft, so they stay valid.
  - `provisional`: the full text with a "provisional: not checked" badge.
  - `abstained`: the banner only. The draft sits behind "Show unverified draft".
  - `incomplete` or `error`: "Connection lost before checking finished" or the error, with a retry button. Any draft sits behind the same unverified control.
- The OpenAPI artefacts are regenerated: the CLI prints the document, then `pnpm api:types` runs. `status` is optional in TypeScript because of `#[serde(default)]`, so the app still type-checks against an older server, and a missing status is treated as `provisional`.

### 4.8 Python lab

A new `lumen_lab/shown.py` provides `shown_answer(events) -> Shown(text, status) | None`, which follows the same rules as `final_answer`. Every grader uses it:
- `trust.py`
- `stage2.py`
- `selective.py`
- the audit rows in `cli.py`
- `claimaudit.py`
- `audit.py`

Failed runs, which today have a `done` and count as answered (`trust.py:89`), become errors and drop out of the answered set. That changes metrics only on runs that had an error. The change is stated in the devlog, and a test pins it.

**Past figures.**
- Ledger row 5, the M23 results and the answer-quality results gain the note "graded on the full draft, not the shown text". The stored rows have no claim spans, so nothing is recomputed. The regrade is on the owner list, blocked on the hosted LLM.
- The blind audit sheets are left unchanged. Their README and the ledger state that the sheets show drafts. Before anyone labels, the owner decides whether to label them as they are (which measures draft correctness) or to regenerate them from a new hosted run. That decision is an owner item.
- The sheet tool refuses to overwrite a labels file that has any non-empty cell, and a test covers it.

### 4.9 Mock for constructed answers

`MockOptions` gains two fields. Both keep `Default`, and existing constructors add `..Default::default()`. The `mock-llm` CLI command does not expose them.
- `reply: Option<String>` replaces the whole reply.
- `fail_after: Option<usize>` sends `{"error":{"message":"mock failure"}}` after that many words. The provider client already reports that as an error (`wire.rs` about 134).
- `drop_after: Option<usize>` ends the body after that many words with no `[DONE]`, which tests R10.

`tests/api.rs` gains `mock_llm_with(MockOptions)` and `engine_with_mock(MockOptions)`, and the existing helpers call them with `Default::default()`. Each constructed case uses its own question and its own engine, so no case is answered from the cache. The cache test repeats a failed request on purpose.

Constructed cases on the existing lifetimes corpus:
- **Partly unsupported:** two supported corpus sentences and one fabricated sentence ("Lifetimes were introduced in 1850 by the Royal Society."), so coverage stays near two thirds and calibration does not abstain. The supported sentences are copied from the test corpus when the test is written.
- **Abstained at generation:** an unsupported-only reply, which triggers `none_supported` under strict.
- **Failed:** `fail_after: Some(3)`, and separately `drop_after: Some(3)`. The tests first assert, as a precondition, that an `Error` event was emitted (for `fail_after`) or that `Done` has status `failed`.
- **Precondition for the other cases:** each test first asserts the claim verdicts it depends on: one supported and one unsupported for the partly unsupported case, none supported for the abstain case. A change in the lexical verifier's thresholds then fails the precondition, not the behaviour assertion.

### 4.10 Docs, ledger and README

- **`docs/book/src/api.md`:**
  - The done payload gains `status`.
  - Line 62 is rewritten as a plain description: the OpenAI-compatible stream sends the final text in one chunk when checking is done, and the native `/v1/query` stream sends draft tokens followed by `done` with its `status`.
- **Latency:**
  - One idle-machine run, with Docker stopped and nothing else running, goes in a new file under `benchmarks/results/`, labelled measured, with the spread and the machine state.
  - Ledger row 14, README line 262 and `limits.md` line 9 cite it.
  - The busy-machine run stays in the ledger history.
- **README:**
  - Line 29: "a guard catches some of them (7 of 15 and 15 of 20, model-judged)".
  - Line 30: names the label type, synthetic-retrieval-labelled.
  - Line 108: becomes "screened, not measured".
  - The release wording says there is no release yet.
- **`docs/book/src/concepts.md` line 61:** rewritten to describe the status, the one-chunk OpenAI stream and the unverified controls.
- **`CHANGELOG.md`:** created, with an "Unreleased" section listing §8.
- **Devlog:** an entry listing each regression test and its failure on the parent commit.

## 5. Files

| File | Change |
| --- | --- |
| `crates/lumen-core/src/events.rs` | `AnswerStatus`, `Done.status`, `FinalAnswer`, `FinalError`, `final_answer`, tests |
| `crates/lumen-server/src/answer.rs` | `failed` and the status through `Finished`; no verify or `remember` after failure; status and shown text stored on the trace |
| `crates/lumen-llm/src/client.rs`, `wire.rs` | an end of stream with no end marker is an error |
| `crates/lumen-server/src/provenance.rs`, `api/routes.rs` (promote) | shown text and status; promote refuses non-answers |
| `crates/lumen-store/src/records.rs`, the store's trace queries, `migrations/sqlite/0007_answer_status.sql` | persisted status |
| `crates/lumen-server/src/api/openai.rs` | buffered stream, keep-alive, error chunk, `status` |
| `crates/lumen-server/src/mcp.rs` | §4.5 |
| `crates/lumen-server/src/mock.rs` | `reply`, `fail_after`, `drop_after` |
| `crates/lumen-server/tests/api.rs` | §9 tests |
| `crates/lumen-cli/src/main.rs` | progress to stderr, `render`, exit codes, tests |
| `web/src/lib/use-ask.ts`, `lib/final-answer.ts`, `lib/pipeline.ts`, `screens/ask.tsx`, `components/corpus-field.tsx`, `api/backend.ts` and its replay recordings, `api/openapi.json`, `api/schema.d.ts` | §4.7 |
| `python/lumen_lab/shown.py`, `trust.py`, `stage2.py`, `selective.py`, `cli.py`, `claimaudit.py`, `audit.py` and their tests | §4.8 |
| `benchmarks/audit/2026-11-20-blind-answer-audit/README.md` | the note that the sheets show drafts |
| `crates/lumen-store/src/meta.rs` | the migration list (about 17–37), the trace SELECT (about 105), the row mapper (about 214), the INSERT (about 1098), the summary query (about 1139) |
| `crates/lumen-cli/src/main.rs` (about 481) | `MockOptions { .., ..Default::default() }` |
| `docs/book/src/api.md`, `concepts.md`, `limits.md`, `README.md`, `docs/claims-ledger.md`, `CHANGELOG.md`, `docs/devlog/` | §4.10 |
| `benchmarks/results/` | the idle-machine latency result |

`web/src/screens/observatory.tsx` is not touched.

## 6. Data and control flow

Engine: retrieval → tokens → (`Error`?) → verification → `Abstain`? → `Done { status }` → trace saved with its status.

| Surface | Flow |
| --- | --- |
| OpenAI stream | role chunk → keep-alives → final chunk → stop chunk with `lumen` → `[DONE]`; or an error chunk with no `[DONE]` |
| OpenAI non-stream | the same content plus `status`; 502 problem response on failure |
| MCP | one text result, or a tool error |
| CLI | tokens to stderr → `render` → stdout, stderr and exit code |
| Web | draft view while streaming → the status view on `done`; `incomplete` or `error` otherwise |

## 7. Edge cases

| Case | Behaviour |
| --- | --- |
| Partial completeness on a non-strict run | `provisional`; the text keeps the partial note (tested) |
| Strict run with every sentence unsupported | `none_supported` abstains, so `abstained` (tested through the mock) |
| `Verified` with no `verified_answer` | Impossible by construction (§4.2), pinned by a unit test |
| Provider error mid-generation | `failed` on every surface (tested through `fail_after` and `drop_after`; never cached) |
| Engine task ends without `Done` or `Error` | OpenAI: error chunk. CLI: exit 1. Web: `incomplete` |
| Client disconnects while buffering | The send fails and the task ends |
| Generation longer than a minute | A keep-alive every 15 s |
| Old stored events without `status` | `provisional` |
| Old traces without `status` | `abstained` if they abstained, otherwise "recorded before status was stored" |

## 8. Compatibility

**Breaking:**
- OpenAI streaming clients receive the final text in one chunk at the end, not token by token.
- Failed OpenAI streams no longer end with `[DONE]`.
- `lumen ask` stdout holds only the final text, and stderr shows progress, never the draft; `--json` still prints every event. An abstain exits 2 and an error exits 1, where both used to exit 0.
- A provider stream that ends without `[DONE]` is now an error, not an answer.
- MCP text: a provisional answer gains a prefix. Failures were already tool errors.
- Provenance export: `prov:value` is the shown text, not the draft.
- Promote-to-eval refuses failed traces.
- The OpenAI content and `lumen ask` stdout carry the provisional prefix on provisional answers.
- A provider stream that stops at the token limit is an error.
- Lab graders score the shown text; failed runs leave the answered set.
- Web `AskState.status` gains `incomplete`.

**Additive:**
- `status` in `Done`, the `lumen` object, MCP structured content and stored traces.
- A Rust client that deserializes `Done` with `deny_unknown_fields` would reject the new field. No such client exists in this repository. The change is listed in the changelog.

**Unchanged:**
- The native `/v1/query` stream still sends tokens, which the web draft view needs.
- `--json` keeps its shape, apart from the new `status` field.

## 9. Testing strategy

Tests are written first. Each behavioural test is run against the parent commit, using a test-only copy of the new mock options where the old mock cannot construct the case. Its assertion failure is recorded in the devlog.

- **api.rs, OpenAI stream (behavioural):**
  - Partly unsupported: the stream content does not contain the unsupported sentence, and equals the non-stream content. On the old code the stream contains it.
  - Abstained at generation: the stream content is the abstain message, and no draft token appears. On the old code the draft streams.
  - Failed: the raw SSE body (not `sse_events`, which drops `[DONE]`) ends with an error chunk and has no `[DONE]`. On the old code it ends with `[DONE]`.
  - Dropped body (`drop_after`): `failed`. On the old code it reads as a finished answer.
  - Cache: a failed request repeated on the same engine is `failed` again. On the old code the repeat returns the cached partial text as an answer.
  - The status is `verified`, `abstained`, `provisional` (verify off) and `failed` in each case.
- **api.rs, native stream:** `done.status` is present and correct, and a failed run is not `verified`. On the old code the failed run's `done` looks like a normal answer.
- **mcp:** the three constructed cases through `ask_knowledge`.
- **store:** the status and shown text round-trip. A database built at `0006` with abstained and answered rows migrates to `0007`: abstained rows get `abstained`, and the others stay `NULL`.
- **provenance and promote:** the export has the shown text; promoting a failed trace is refused.
- **llm:** per wire kind, a body with no end marker yields an error.
- **keep-alive:** the stream builder takes the interval as a parameter. A test with a short interval and a slow mock sees a keep-alive comment before the content.
- **CLI:** `render` over captured event lists from the three constructed cases plus a no-`Done` case, covering stdout, stderr and the exit code. A small integration test runs `ask` against the in-process engine and checks the exit code.
- **web:**
  - reducer: `incomplete`, `error` stays terminal, and `done` sets the final text
  - `lib/final-answer.ts`: one test per rule
  - `answer.tsx` and `ask.tsx`: each status view, and the unverified controls
  - `phaseOf('incomplete')`
  - the replay status fallback
- **core:** `final_answer` rules; `verified_text` is non-empty whenever a claim is supported.
- **python:** `shown_answer` under each status. Each grader uses it. A failed run leaves the answered set.
- **web:** the verified view shows `verified_answer`, including the partial note.
- **Gates:**
  - Rust: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
  - Web: `pnpm test` and `pnpm lint`.
  - Python: `uv run pytest`, `uv run ruff check .` and `uv run mypy lumen_lab`.
  - The quality gate, `lumen-lab gate --collection smoke --eval-set smoke-150` as in `eval-gate.yml`, run locally in the background with Docker stopped. No verdict changes, so the gate must not move.

## 10. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| Clients relied on token streaming from `/v1/chat/completions` | Perceived slowness | Keep-alives; changelog; documented behaviour |
| Scripts relied on exit 0 or on the draft in stdout | Script breakage | Changelog; `--json` unchanged |
| The migration fails on an existing database | The server will not start | Nullable column; a migration test on a database built at `0006` |
| A missing end signal treated as an error breaks a provider | Answers fail | A test per wire kind; the error message names the cause |
| Overwriting labels typed since the sheets were made | Lost human labels | The sheet tool refuses to overwrite non-empty label files |
| Lab figures graded on drafts stay in the ledger | Overstated or understated quality | Relabelled now; the regrade is on the owner list, blocked on the hosted judge |
| A noisy idle run | A wrong latency figure | Docker stopped, nothing else running; the spread is reported |

## 11. Alternatives considered

| Alternative | Decision |
| --- | --- |
| Stream sentence by sentence after each check | Rejected for this phase. Verification is batched per answer. |
| Stream tokens, then retract | Rejected. The OpenAI protocol cannot retract. |
| Infer the status from `verified_answer.is_some()` | Rejected. The partial note makes it `Some` on non-strict runs. |
| Send no `Done` after an error | Rejected. The trace would not be saved. `Failed` keeps it and is never presentable. |
| Derive the status on replay instead of storing it | Rejected for new traces, because replay cannot know whether the run was strict. Kept as the fallback for old rows. |

## 12. Acceptance criteria

1. R1–R11 each hold, shown by the named tests in §9 or a named document change.
2. Every behavioural test in §9 fails on the parent commit on its assertion. The devlog lists each one with its failure.
3. All gates in §9 pass.
4. The latency figure in the ledger, the README and `limits.md` cites the new idle-machine result.
5. `api.md`, the README, the changelog and the devlog are updated.
