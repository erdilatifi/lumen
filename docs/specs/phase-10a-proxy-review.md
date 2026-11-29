# Goldfish review: phase-10a-proxy (pass 1)

1. **Issue**: Filter mode forwards upstream with `stream:false`, but nothing bounds the wait before the first client byte, and the spec drops the roadmap's stated cost. Also, the verify gate in the engine is `try_acquire_owned` with 2 permits and answers 503 `verify/busy` (api/verify.rs:117, engine.rs:52). The spec says only "share `verify_permits`".
   **Why**: Ambiguous and untestable. A proxy that 503s a client's chat call under 3 concurrent requests breaks "works unmodified".
   **Scenario**: Three app threads call the proxy; the third gets `verify/busy` in place of an answer, and the OpenAI SDK retries or errors.
   **Change**: Say proxy waits on the semaphore (bounded queue, `--max-queue`, 503 with Retry-After beyond it), give the permit count, add a concurrency test.

2. **Issue**: Provisional semantics contradict the code. `Enforcer::apply` already builds `verified_text` from the certificate threshold and sets `released = any released sentence`. The spec says a provisional answer "still returns only supported sentences, but they are not released", and sets `released=false` by hand.
   **Why**: In `filter` mode a client receives text the certificate does not cover. That is the guarantee the product sells. The spec also does not say whether the text is the threshold-released set or the plain supported set.
   **Scenario**: The alias moves to a new snapshot; users get uncertified text labelled `verified_text` in `content`, with `status` only in a side field and the header.
   **Change**: Decide explicitly: in `certified`/`high` with a model mismatch either block (409/502) or return content plus a visible appended line, never silent. Name the field that holds the text. Test both `filter` and `annotate`.

3. **Issue**: S13 is wrong about the current files. `deploy/Dockerfile` has no `LUMEN_HOST`; its CMD hard-codes `lumen serve --host 0.0.0.0` (Dockerfile:35). Compose publishes `127.0.0.1:7700` already. `LUMEN_HOST` does not exist in the repo.
   **Why**: The control as written describes a mechanism that is not there, and the test would pass or fail on a string match. With S5 (`--expose` required for non-loopback) the container `0.0.0.0` serve would fail unless the spec says how.
   **Scenario**: Someone adds the proxy to compose with `--host 0.0.0.0` and no `--expose`: startup refuses, or `--expose` is added and publishing drifts to `0.0.0.0:7702`.
   **Change**: State the real fix: introduce `LUMEN_HOST` (applies to serve and proxy), the CMD reads it, and the test also asserts every compose `ports` entry for 7702 starts with `127.0.0.1:`. Say whether S5 also covers `serve`.

4. **Issue**: Token model has gaps. (a) No minimum length or entropy for a `LUMEN_PROXY_TOKEN` or `--token-file`. (b) "Printed once" conflicts with a token file that is reused: a second start prints nothing, and the user may have lost it. (c) File permissions are unspecified (0600 on Unix, ACL on Windows, the dev machine). (d) The `/healthz` exemption skips Host and Origin checks or not? (e) Token accepted only as `Authorization: Bearer`? `api-key` header and query string are not addressed. (f) No rate limit or lockout on failures.
   **Why**: S1/S2 tests only cover the happy cases and cannot catch these.
   **Scenario**: `LUMEN_PROXY_TOKEN=test` is accepted; or the token file is world-readable on a shared host.
   **Change**: Require at least 32 chars from env/file, create the file with 0600 and a Windows owner-only ACL, accept Bearer only, run Host and Origin before the token and also on `/healthz`, add `lumen proxy --show-token`, and add tests for each.

5. **Issue**: Host/Origin rules are incomplete. Requests without an `Origin` header (curl, SDK) are allowed, which is intended, but `Sec-Fetch-Site`, absent or duplicate `Host`, IPv6 forms, trailing dots (`localhost.`), uppercase and userinfo are not specified. `--allow-host`/`--allow-origin` take wildcards or not? With `--expose`, the Host allowlist must include the public name or every request fails.
   **Why**: S3 and S4 pass on the obvious input and leave bypass cases.
   **Scenario**: `Host: localhost.evil.test`, `127.0.0.1.evil.test`, or `Origin: null` from a sandboxed iframe.
   **Change**: Specify exact, case-insensitive match after stripping one port; reject a missing, multiple or malformed Host; refuse `Origin: null`; no wildcards; `--expose` requires at least one `--allow-host`. List these as table-driven cases in `rejects_foreign_host_header`.

6. **Issue**: Upstream URL hardening is thin. S6 fixes the URL but does not require `https` for non-loopback upstreams, does not bound the Azure query/path handling, and `GET /v1/models` forwards what query string? The upstream response headers and bodies are handed back to the client with no allowlist (a `Set-Cookie`, `Location`, or upstream `x-*` header passes through). `--upstream` may embed userinfo (`https://user:pass@host`) which reqwest turns into basic auth and which would appear in logs and the startup line.
   **Why**: S7/S8/S9 cover only requests out. Response headers and URL secrets are an open leak path.
   **Scenario**: `--upstream http://key@host` printed at startup; upstream returns `Set-Cookie` forwarded to a browser-adjacent client.
   **Change**: Reject userinfo and plain `http` unless loopback or `--allow-insecure-upstream`; forward only `content-type` and a short allowlist of response headers; redact the URL in logs; add tests for each. Strip the query from `/v1/models` forwarding.

7. **Issue**: Streaming and annotate edge cases are underspecified. Missing: client disconnect mid-stream (does the upstream request get cancelled, and is verification skipped); `data:` events split across TCP chunks; SSE comments or keep-alives; upstream sending `[DONE]` twice or never; `choices[]` with `index` other than 0; `finish_reason: length` truncating mid-sentence (verifier on a cut sentence); `stream_options.include_usage` in `annotate` (usage chunk arrives after finish and before `[DONE]`; where does the `lumen` chunk go); unbounded buffer for the accumulated text (S12 limits only request bodies); an upstream that streams forever.
   **Why**: These cause hangs, leaked upstream spend and unbounded memory; none is testable as written.
   **Scenario**: A browser client closes the tab; the proxy keeps reading 30 s of tokens and then runs verification nobody reads.
   **Change**: Add a bounded response size (`--max-response-bytes`) and total stream deadline, cancel upstream on client drop, an incremental line-framed SSE parser with a test fed one byte at a time, and the exact order of final chunks with `include_usage`. State the behaviour on `finish_reason: length`.

8. **Issue**: R4 evidence parsing is ambiguous. `Context:` heading rule says "up to the next blank line followed by a `Question:` line, or to the end" — which wins when a blank line comes first; are tag matches case-sensitive, nested, or unclosed; what if a user (not a tool) injects `<context>` text into the last user message in a chat app; "most word overlap" tokenisation is undefined; `system` evidence by default includes the instructions prompt, so an instruction such as "answer in English" can support claims. Passage `source` strings `tool:<n>` use which n (message index or ordinal)?
   **Why**: Acceptance 3 and 5 cannot be checked against an undefined grammar, and defaults can wrongly "support" an answer from the system prompt.
   **Scenario**: A system prompt that says "The refund window is 30 days" supports a hallucinated refund claim, reported as verified.
   **Change**: Give a small formal grammar, tokenisation (lowercased alphanumerics, no stoplist) and numbering rule, test fixtures per branch, and either drop `system` from the default or document the consequence in the first section of the docs. The roadmap lists `system` as default, so flag this as a conscious decision.

9. **Issue**: Passage truncation silently drops evidence (64 kept by overlap). Selection uses the answer, so the evidence most likely to contradict the answer, with low overlap, is dropped. The roadmap says selection uses the engine's own retrieval; the spec uses word overlap.
   **Why**: A contradicting passage being dropped turns a `contradicted` into `unsupported` or worse `supported` from a weaker passage. This also deviates from roadmap §4.4.
   **Scenario**: 200 chunks of a policy doc; the one saying "limit is 3, not 5" is dropped.
   **Change**: Use the engine's retrieval or state the deviation, report `warnings: ["evidence truncated: kept 64 of 200"]`, and add a measured check on a freeze case with extra distractors.

10. **Issue**: Certificate compatibility needs more than the one test. `CertificateFile` has `deny_unknown_fields` (issue.rs:92), so certificates with `generator` cannot be read by older binaries, and the digest of any new certificate changes. Also `Binding` already hashes verifier and assurance but not generator, so the generator is covered by `certificate_sha256` and not by `binding_sha256`; the monitor's `bind` and `lumen certify status` need to show it. The proxy requires a generator, so every existing certified user must reissue.
   **Why**: "unchanged" is true for old files, but the migration and the downgrade path are unstated.
   **Scenario**: A team reissues with `--generator`, rolls back one machine, and the older binary refuses the file.
   **Change**: Document the one-way nature, add a test that a file without `generator` round-trips byte-identical through read and write, and say how a user adds a generator to an existing certificate without a fresh labelling run (they cannot, because it changes the digest; say so).

11. **Issue**: `--model` pinning vs `model` aliasing. The request `model` is compared with `--model` as strings, but the upstream returns `gpt-4o-2024-08-06` for a request of `gpt-4o`. With `certified` the generator must equal both, so almost every real request flags provisional (or 409).
   **Why**: The feature is unusable on OpenAI as specified, or constantly provisional, and the spec never names the supported ids.
   **Scenario**: Request `gpt-4o`, certificate generator `gpt-4o-2024-08-06`: 409 on the request, yet sending the dated id works only if the client changes code.
   **Change**: Define a rule: pinned `--model` replaces whatever the client sends (proxy rewrites `model`) or the request must equal the dated id; the response check is exact equality against the dated id. Test with an alias pair.

12. **Issue**: T11 is under-specified and partly unmeasurable. The runner measures a mock with fixed delay, so verification time comes from the 5-sentence answer only; evidence size, passage count and answer length are not fixed; "idle machine" is not checkable; the filter streaming "time to first byte" equals total by construction. The mock's `--generation-ms` spreads delay across words but the real upstream variance is absent. The "hope" of 1.5 s is a target dressed as a measure.
   **Why**: The ledger row could be read as a general latency claim.
   **Scenario**: Result quoted as "adds 0.9 s" for a 60-word answer; a 500-word answer with 64 passages is 10x worse.
   **Change**: Fix the workload (passage count, characters, 5/20/60 sentence answers), record verifier threads and RAM, report added p95 per size, and label the row "mock upstream, lite profile, CPU, N sentences". Drop the hope or move it to the ledger's criterion field.

13. **Issue**: Log redaction test (`logs_never_contain_secrets`) only searches for the token and upstream key. Request bodies, evidence text, upstream error bodies and `--upstream` URL may be logged elsewhere; the roadmap principle says nothing is logged with text unless asked. Panic messages and `tracing` span fields are not covered. Upstream 4xx bodies are passed back and may echo the key (some gateways echo the Authorization header in errors).
   **Why**: Partial redaction proof.
   **Scenario**: An upstream 401 body that quotes the bearer value is forwarded to the client and logged at debug.
   **Change**: Test with a canary in the evidence and answer as well, scrub the upstream key from forwarded error bodies, and log bodies never at any level without an explicit flag.

14. **Issue**: Smaller gaps. R2 forbids `NAME = OPENAI_API_KEY` but not a proxy token set equal to another well-known key variable; S10 compares equality only after trimming rules are undefined (trailing newline from a file). R9 `status` has `provisional` but R5 pass-through marks use `unverified` for 422 or error paths with no header. R10 exit code 2 collides with the CLI's existing conventions (verify uses 3 for a missing model) and `--check` is a flag on the long-running command, which is awkward in clap. R11 `/v1/models` is forwarded with the client's query and returns upstream data without a token check on upstream failure. S14 Unix socket skips the Host rule (no Host over a socket) and its file mode race (create, then chmod). `reqwest` pinned as `rustls` only, so Azure private CAs and corporate proxies are unaddressed. Docker compose and the TLS recipe are 10b scope but S13 touches them.
   **Why**: Each is a small hole a test author would have to guess.
   **Scenario**: Token file with trailing newline fails the equality check against env var with none.
   **Change**: Trim ASCII whitespace for secrets and say so, make `--check` a subcommand `lumen proxy check`, create the socket under a 0700 directory, and list the proxy and corporate-CA story as out of scope.

## Score

6. The architecture and threat table are sound and mostly match the code, but the provisional/certificate semantics, the Docker claim, the verify-gate contention, evidence grammar and streaming edge cases need decisions before anyone can implement and test against them.


# Goldfish review: phase-10a-proxy (pass 2)

Verdict: the spec is much tighter than pass 1 and nearly implementable. The threat table maps to concrete tests, the evidence grammar and numbering are precise, and the code claims I checked hold (`Enforcer::new/check_assurance/apply` signatures, `deny_unknown_fields` on `CertificateFile`, `Limits` defaults 64/200/1 MiB, exit codes 2 and 5, compose ports all `127.0.0.1:`, `serve --host` default). Four gaps would still force an implementer to guess: what `lumen.status` means in each mode, how pass-through is delivered to a client that asked for streaming, how the admission queue is counted against the upstream call, and a body-rewrite rule that breaks the commonest streaming client in filter mode. The rest are minor.

Score: 7/10

1. **Issue** (blocking): `lumen.status` semantics are undefined. **Why**: R9 lists `verified|unverified|provisional|abstained`, but never says when `verified` applies. Filter without a certificate has a natural rule (non-empty `verified_text`). Annotate returns everything, so "verified" could mean every sentence supported, any sentence supported, or just that verification ran. **Scenario**: two implementers give a half-supported annotate answer different statuses, and the SDK test asserting `lumen.status` has nothing to assert against. **Change**: add a table. Filter, no certificate: non-empty released text is `verified`, empty is `abstained`. Filter with a certificate: same on the released text. Annotate: pick one rule (for example `verified` if at least one sentence is supported or released, `abstained` if none) and say it; per-sentence verdicts stay in `report`.

2. **Issue** (blocking): pass-through delivery for clients that asked to stream is unspecified. **Why**: Data flow (filter) always forwards `stream:false`, then "wraps as SSE". For R5 reasons known before sending (`tool_calls` forced, `structured_output`, `n_gt_1`, `images`, `no_evidence`) nothing needs verification, yet the spec does not say whether the proxy streams straight through or buffers. If it buffers, a non-stream `message.tool_calls` must be converted to `delta.tool_calls` (with `index`), and `n>1` to multiple `choices` chunks; none of this is described. R6's appended line also has no stream form. **Scenario**: an agent framework streams a tool-calling request through the proxy and gets malformed SSE, or loses streaming it did not need to lose. **Change**: say that request-side pass-through reasons forward the request unchanged (stream stays stream) and relay the upstream bytes through the header filter, adding `X-Lumen-Status` and `X-Lumen-Reason`. For `no_evidence` with `pass` in a stream, append the visible line as a final content delta before the upstream finish chunk. For response-side reasons (`tool_calls` in a non-stream reply, `empty_answer`) state the exact SSE conversion. Add a test per reason for stream and non-stream.

3. **Issue** (blocking): queue and permit accounting contradicts the data flow. **Why**: R12 says the 503 happens "before anything is sent upstream" for requests "waiting", but a request only waits for a verify permit in step 6, after the upstream call (up to 120 s). At admission time nobody is "waiting" yet. S14's test (2 permits, queue 1, 3 succeed, 4th gets 503) only works if the bound is on admitted in-flight requests (permits + queue), held from admission until the response is sent. **Scenario**: an implementer counts waiters at step 6; the 503 never fires early, and many requests spend upstream tokens and then wait. **Change**: define an admission counter capped at `verify_permits + max_queue`, taken before the upstream call and released when the response ends, so upstream calls count against it. Say how long a request may wait for a permit (a verify-wait timeout, or reuse the deadline).

4. **Issue** (blocking): request body rewrite rules are missing. **Why**: filter forces `stream:false`, but `stream_options` is still in the client body. OpenAI rejects `stream_options` when `stream` is false (400). The spec never lists which body fields are rewritten, dropped or forwarded verbatim (`stream`, `stream_options`, `model`, `n`, `logprobs`, `store`, `user`). **Scenario**: any streaming client with `include_usage` (the openai SDK and LangChain commonly set it) gets a 400 from the upstream in filter mode. R7 also promises a usage chunk from `stream_options.include_usage`, which depends on this. **Change**: add a "forwarded body" rule: copy the JSON as-is, set `model` if pinned, set `stream` per mode, remove `stream_options` when forcing non-stream (and set `include_usage:true` on annotate streams if usage should be relayed). Add a test with `include_usage` in filter mode.

5. **Issue** (minor): the SDK test does not match the roadmap's environment condition. **Why**: the roadmap requires the SDK test to run "in the same environment as the proxy, with all three variables set" (`OPENAI_API_KEY`, `LUMEN_UPSTREAM_API_KEY`, `LUMEN_PROXY_TOKEN`). The spec sets two, does not set `LUMEN_PROXY_TOKEN`, and does not say where the test gets the token. **Scenario**: the regression this test exists for (the proxy picking up `OPENAI_API_KEY` as the upstream key) is not exercised. **Change**: launch the proxy with all three variables in its own environment, `OPENAI_API_KEY` equal to `LUMEN_PROXY_TOKEN`, upstream key different, and assert the mock saw only the upstream key.

6. **Issue** (minor): the Docker control inverts the roadmap line. **Why**: the roadmap says the image "binds to localhost unless told otherwise". The spec sets `ENV LUMEN_HOST=0.0.0.0` and tests compose only; a bare `docker run -p 7700:7700` still publishes on all interfaces, and `lumen serve` has no Host, Origin or token checks. It is not listed in "Ambiguities resolved". **Scenario**: a user follows a bare `docker run -p` snippet and exposes the unauthenticated engine. **Change**: list it as a deviation, put `-p 127.0.0.1:7700:7700` in the docs, and make the static test also scan README and docs for bare `-p N:N` examples.

7. **Issue** (minor): S11 has no real test. **Why**: the roadmap says every threat-model item has a test; "review check" is not one. **Scenario**: the warning silently disappears from the docs page. **Change**: add `proxy_docs_state_evidence_is_untrusted`, a CI check that the docs page contains the required sentence and the `--evidence tool,context` example.

8. **Issue** (minor): S12 refers to a "verified counter" that is not defined. **Why**: no metric, endpoint or test hook is specified, and `spawn_blocking` verification cannot be cancelled once started. **Scenario**: the test cannot be written. **Change**: name the counter (a `ProxyState` atomic exposed to tests, or a log-line count) and say cancellation applies only before the permit is taken or the verifier starts.

9. **Issue** (minor): key scrubbing with an empty or partial key. **Why**: R2 allows a missing upstream key; replacing "every occurrence" of an empty string corrupts the body. Providers also echo truncated keys (`sk-...abcd`). **Scenario**: a local upstream with no key returns a mangled error body. **Change**: skip scrubbing when the key is empty; also scrub the JSON-escaped form; add the empty-key case to `logs_never_contain_secrets`.

10. **Issue** (minor): annotate with a model mismatch leaves non-stream content rules half-defined. **Why**: R8 says non-stream annotate returns upstream content unchanged, but the provisional rule appends a visible line in annotate (stream: a last delta). The non-stream form is not stated. **Scenario**: stream and non-stream annotate behave differently. **Change**: state whether non-stream annotate also appends the line, and test both.

11. **Issue** (minor): the roadmap's "certified and high refuse to start without a certificate" is reinterpreted without saying what `--assurance high` or `exact` with no certificate does. **Why**: Terms treat presets as certificate-side names, but `high` is also an assurance value, and the spec allows the proxy with no certificate at any assurance. **Scenario**: a reviewer expects `lumen proxy --assurance high` to refuse. **Change**: say explicitly that no certificate means an uncertified proxy at any assurance (`report.certificate` absent), and record it as a deliberate deviation.

12. **Issue** (minor): token and file edge cases. **Why**: precedence between `LUMEN_PROXY_TOKEN` and `--token-file` when both are set is not given. On Windows the "inherits user-profile ACL" claim fails when `--data` points outside the profile, leaving the token readable by other users. The `Bearer` scheme case rule is not stated. **Scenario**: a shared Windows host leaks the token. **Change**: order sources (flag, env, data file), warn at startup if the token file is outside the user profile on Windows (or set an owner-only ACL), and accept the scheme case-insensitively with exactly one space.

13. **Issue** (minor): routing and framing details. **Why**: R11 does not say what a wrong method on a known path returns (405 or 404), nor how trailing slashes or `//` are treated. Filter-mode streaming does not say the first chunk carries `delta.role:"assistant"`. An upstream event holding both content and `finish_reason` is not covered by the R8 hold-back rule. **Scenario**: SDK parse differences and ordering bugs. **Change**: 405 `proxy/unsupported-route` with `Allow`, exact-match paths, a role delta in the first content chunk, and the parser splits a combined content and finish event. One test each.

14. **Issue** (minor): the `LUMEN_HOST` default interacts with `--expose`. **Why**: an ambient `LUMEN_HOST=0.0.0.0` (as the image sets) makes `lumen proxy` refuse to start without `--expose`, which is correct, but the error must say where the host came from. **Scenario**: a user sees a bind refusal without knowing an env var caused it. **Change**: name the source (`LUMEN_HOST` or the flag) in the startup error and test the message.


# Goldfish review: phase-10a-proxy (pass 3)

Score: 8/10

Verdict: implementable, every pass-2 finding is resolved and every threat row has a named test; two behaviours (SSE framing, block-on-mismatch in non-streaming annotate) still need a decision, and a handful of minor gaps remain.

Code claims checked: `Enforcer::new/check_assurance/apply` signatures and the `released`/`verified_text` behaviour in `enforce.rs`, `Report.verified_text` and `CertificateInfo` in `format.rs`, and the roadmap Phase 10 scope and threat model.

| Pass-2 finding | Status |
|---|---|
| 1 status semantics | Resolved (R9 table, one test per cell) |
| 2 pass-through delivery for streaming clients | Resolved (R5 delivery section, two named tests; see minor 3) |
| 3 admission and queue accounting | Resolved (R12 admission slots, S14 matches) |
| 4 forwarded body rules | Resolved (R14, `filter_drops_stream_options`) |
| 5 SDK test environment | Resolved (three variables, mock sees only the upstream key; see minor 7) |
| 6 Docker deviation | Resolved (S13, deviation stated, `-p` scan) |
| 7 S11 test | Resolved (`proxy_docs_state_evidence_is_untrusted`) |
| 8 verified counter | Resolved (atomics on `ProxyState`, R12) |
| 9 key scrubbing edge cases | Resolved (empty key, JSON-escaped, partial keys out of scope) |
| 10 annotate non-stream provisional | Resolved for provisional; block is still open (blocking 2) |
| 11 no certificate at any assurance | Resolved (Terms, deviation recorded, `uncertified_runs_at_any_assurance`) |
| 12 token edge cases | Resolved (source order, Windows warning, scheme rule) |
| 13 routing and framing | Resolved (405, exact paths, role delta, split event) |
| 14 `LUMEN_HOST` source in error | Resolved (S5 test asserts the source) |

## Blocking

1. **Issue**: SSE framing is defined as "buffers bytes until `\n\n`" and reads "the `data:` lines". **Why**: the SSE format also allows `\r\n\r\n` and `\r\r` as event ends, a `data:` field with no space after the colon, and several `data:` lines in one event that join with `\n`. **Scenario**: an upstream gateway that writes CRLF never completes an event; the buffer grows to `--max-response-bytes` and the request ends with `upstream_too_large`, while `sse_parser_handles_one_byte_at_a_time` passes on LF input. **Change**: define the parser as the WHATWG event-stream rules (CRLF, LF or CR ends a line, an empty line ends the event, one optional space after the colon, multiple `data:` lines joined with `\n`), and add `sse_parser_accepts_crlf_and_multi_line_data`.

2. **Issue**: `--on-model-mismatch block` is defined for `filter` (502) and for streaming `annotate` (acts as provisional), but not for non-streaming `annotate`. **Why**: nothing has been sent yet in that case, so both a 502 and a provisional reply are defensible, and R8 says non-streaming annotate returns the upstream content unchanged. **Scenario**: two implementers return different results for the same request, and `model_mismatch_blocks_when_asked` has no case to assert. **Change**: state it (the natural rule is 502 `proxy/model-mismatch`, since the text is still held) and add the case to the test.

## Minor

1. **Issue**: the provisional text in `filter` mode is "`verified_text` before certificate release", but `Enforcer::apply` overwrites `report.verified_text` in place. **Why**: the implementer must capture the uncertified text before calling `apply`, and the spec does not say what `report.verified_text` holds in the reply, or what `content` is when the uncertified text is empty. **Scenario**: provisional with no supported sentence sends an empty content plus the provisional line. **Change**: say the text is taken before `apply`, and that an empty text becomes the abstention line followed by the provisional line.

2. **Issue**: more than one pass-through reason can apply (`images` with `n_gt_1`, `no_evidence` with `structured_output`, a forced tool with `no_evidence` under `block`). **Why**: the header and `lumen.reason` carry one value, and `--no-evidence block` could win or lose against the others. **Scenario**: a block-mode proxy forwards an image request because `images` was checked first. **Change**: give a fixed precedence (the R5 list order is fine) and say `block` applies only when `no_evidence` wins. Related: R10 exit 10 (no evidence) and exit 11 (a request-side reason) overlap, because `no_evidence` is itself a request-side reason in R5; say which code wins when both apply.

3. **Issue**: R5 says no `lumen` chunk is added to a relayed pass-through stream, but R13 and the Streaming section end a failed stream with an `unverified` `lumen` chunk. **Why**: for request-side relays (bytes as is) a deadline, oversize or upstream error mid-stream has no defined ending. **Scenario**: the deadline fires on a relayed stream, the connection closes without `[DONE]`, and the OpenAI SDK ends iteration quietly. **Change**: say relayed streams end on these failures with a terminal `lumen` chunk carrying the reason, then `[DONE]`, and test it. R7's "the upstream is always called with `stream: false`" should read "in verified requests" to match R14.

4. **Issue**: filter mode fails open. `verify_timeout`, `verify_error`, `answer_too_large`, `upstream_too_large` and response-side tool calls return the raw upstream answer, and only the no-evidence and provisional cases add a visible line. **Why**: a client that ignores the header or the `lumen` field gets unverified text from a proxy documented as filtering, also under a certificate. **Scenario**: the verifier times out under load and the user sees the full text with no marker in the body. **Change**: append the visible line for every unverified reply in filter mode, or add `--on-unverified pass|block` and document the default as a conscious choice.

5. **Issue**: the `X-Lumen-Status` value is not defined for `/healthz`, `/v1/models` and an upstream 4xx/5xx passed back, though R9 says every response carries it. **Why**: those are neither "error" (the proxy's own problems) nor `unverified` reasons. **Scenario**: `status_follows_the_table` cannot assert a header the spec does not define. **Change**: say these carry no `X-Lumen-Status`, or name the value.

6. **Issue**: there is no consolidated flag table, and some behaviours are unstated. **Why**: R1 lists a few flags; the rest (`--verify-permits`, `--max-queue`, `--max-response-bytes`, `--upstream-timeout-s`, `--allow-*`, `--model`, `--evidence`, `--on-model-mismatch`, `--token-file`, `--data`) are defined in scattered rows. Unstated: whether `--allow-model` checks the client model before or after the pin; whether a `--token-file` that does not exist is created; what loopback means for `--upstream` (`localhost`, 127.0.0.0/8, `::1`); what `proxy token --rotate` does to a running proxy (the token is held in memory); whether the `evidence` counts in `lumen` are sources or passages; how `question` is built when context came from a `Context:` heading; what `proxy check` prints for `dropped` without an answer. **Change**: add a flag table and one line for each.

7. **Issue**: the mock needs capabilities the spec does not list, and several requirements have no named test. **Why**: the SDK test asserts what "the mock saw", which needs a record of received headers (a `--record FILE` flag or an inspection route). The threat tests that need redirects, `Set-Cookie`, slow streams and a 401 that quotes the key presumably use in-process mocks; say so. Untested: Azure (`api-key`, URL as given, `/models` 404), `verify_timeout`, `verify_error`, `answer_too_large`, `upstream_unreachable`, a non-JSON upstream error (502), mid-stream `upstream_error`, the abstention line, the no-evidence `pass` and `block` tests by name, and the `proxy check` exit codes by name. **Change**: add the mock flag and name those tests.

8. **Issue**: smaller wire-format points. (a) Filter mode replaces `content` but forwards `logprobs` unchanged (R14), so the logprobs no longer match the text. (b) Legacy `function_call` and `functions` (request) and `message.function_call` (reply) are not part of the tool-call reasons. (c) In annotate, "pass each parsed event through" does not say whether bytes are relayed raw or re-serialised. (d) If the upstream stream ends with no finish event, the tail does not say whether the proxy invents one. (e) The no-evidence visible line on a reply that has tool calls. **Change**: for (a) drop `logprobs` from the reply in filter mode and add a warning; treat the legacy fields as their tool-call equivalents; relay raw bytes; synthesise `finish_reason: "stop"`; skip the line when the reply has tool calls.

9. **Issue**: roadmap G7 says a certificate binds the evidence-rule hash and prompt-template hash, and the spec checks only `generator`. **Why**: a certificate made with one evidence rule can enforce a proxy running another. **Scenario**: certify with `tool,context`, run the proxy with `all`. **Change**: state that this is deferred (and why `generator` is enough for 10a) or bind the rule, and list it in "Ambiguities resolved".

## Pass 3 resolution

- Blocking 1 (SSE line ends): the Streaming section now follows the WHATWG event-stream rules, tested by `sse_parser_follows_event_stream_rules`.
- Blocking 2 (`block` in non-streaming annotate): it returns 502 `proxy/model-mismatch`, and `model_mismatch_blocks_when_asked` covers all three modes.
- The minor findings are carried into the implementation and fixed there. They are: capture the provisional text before `Enforcer::apply`; pass-through reason precedence; exit codes; the `lumen` chunk on failed relayed streams; filter fail-open on verifier error; and the missing test names.
