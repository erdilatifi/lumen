# Phase 10a: `lumen proxy`, certificate enforcement and the threat model

Source: `docs/strategy/roadmap.md` §4.2 (path A) and §6 Phase 10. Stage 10b (packaging, compose, TLS recipe) has its own spec. Pass 3, revised after `phase-10a-proxy-review.md` passes 1 and 2.

## Problem

A team that already calls an OpenAI-compatible model wants verified answers without changing its code. Path A gives it a local proxy. The client points `OPENAI_BASE_URL` at the proxy. The proxy forwards to the real upstream, verifies the answer against the evidence that was in the request, and returns the verified answer with its verdicts.

A proxy that holds an upstream key and listens on a port is an attack surface. The threat model is part of the feature, and every item in it has a test.

## Terms

- **Assurance** is the verifier setting, as in `lumen verify`: `standard`, `high` (the cascade) or `exact`. Flag: `--assurance`.
- **Certificate preset** is the preset a certificate was issued under: `certified` (α = δ = 5%) or `high` (α = δ = 1%). The roadmap's "certified and high refuse to start without a certificate for the same upstream model id" refers to presets. In the proxy that means: any `--certificate` binds the proxy to one model. "Certified" is never an `--assurance` value.

## Requirements

R1. `lumen proxy --upstream URL [--mode filter|annotate] [--port 7702] [--host H]` serves an OpenAI-compatible API. `--host` defaults to `LUMEN_HOST`, or to `127.0.0.1` when that is unset. The `openai` Python SDK works unmodified with `OPENAI_BASE_URL=http://127.0.0.1:7702/v1` and `OPENAI_API_KEY=<proxy token>`.

R2. Secrets.
- The upstream key comes from `LUMEN_UPSTREAM_API_KEY`, or from the variable that `--upstream-key-env NAME` names. `NAME = OPENAI_API_KEY` is refused, because that variable holds the proxy token on the client side.
- Every secret (upstream key, proxy token from env or file) is trimmed of leading and trailing ASCII whitespace before use or comparison.
- Startup fails if the trimmed upstream key equals the trimmed proxy token.
- A missing upstream key is allowed, for local upstreams, and noted once at startup.

R3. `--upstream-kind openai|azure`.
- `openai` posts to `<upstream>/chat/completions` with `Authorization: Bearer <key>`.
- `azure` posts to the URL exactly as given (deployment path and `api-version` query) with `api-key: <key>`.
- `GET /v1/models` is forwarded to `<upstream>/models` with no query string. On Azure it returns 404 `proxy/unsupported-route`, because deployments have no model list.

R4. Evidence. The grammar is below. The default rule is `--evidence tool,system,context`. `--evidence` takes a comma list from `tool`, `system`, `context`, `user` (the whole last user message) and `all` (every message that is not from the assistant).

R5. Pass-through without verification. The response is marked `X-Lumen-Status: unverified` and `X-Lumen-Reason: <reason>`, and `lumen.status = "unverified"`. Reasons:
- `tool_calls`: the response has tool calls, or the request forces a tool (`tool_choice` that is an object or `"required"`).
- `structured_output`: `response_format.type` is `json_object` or `json_schema`.
- `n_gt_1`: `n > 1`.
- `images`: any content part whose `type` is not `text`.
- `no_evidence`: R4 found nothing.
- `empty_answer`: the upstream answer is empty after trimming.

Delivery of a pass-through.
- **Request-side reasons** (`tool_calls` forced, `structured_output`, `n_gt_1`, `images`, `no_evidence`) are known before the upstream call. The request is forwarded with the R14 body rule but with `stream` as the client sent it, and the upstream bytes are relayed through the S8 header filter with `X-Lumen-Status: unverified` and `X-Lumen-Reason`. No `lumen` chunk is added to such a stream, because the SSE is relayed as is. A non-streaming reply gets the `lumen` field.
- The one exception is `no_evidence` with `pass` (R6). In a stream, the visible line is sent as one extra content delta just before the upstream's finish event; in a non-streaming reply it is appended to `choices[0].message.content`.
- **Response-side reasons** (`tool_calls` in the reply, `empty_answer`) are found after a filter-mode `stream: false` call. For a client that asked to stream, the buffered reply is converted to SSE: one chunk with `delta.role: "assistant"`, then `delta.content` if any, then `delta.tool_calls` with each call's `index`, `id`, `type` and `function` (name and the full `arguments` string in one delta), then the finish chunk with the upstream `finish_reason`, the usage chunk if asked for, the `lumen` chunk and `[DONE]`. In annotate mode these reasons arrive inside the relayed stream, and only the `lumen` chunk at the end carries them.
- Tests: `pass_through_streams_unchanged` (each request-side reason, stream and non-stream) and `buffered_tool_call_becomes_sse` (filter, streaming client, upstream answers with a tool call).

R6. `--no-evidence pass|block` (default `pass`).
- `pass` forwards the request and returns the upstream answer with one visible line appended: `\n\n[lumen: unverified, no evidence found in the request]`. The first time it happens, stderr shows a boxed notice that names `--evidence` and `lumen proxy check`.
- `block` returns 422 `proxy/no-evidence` and sends nothing upstream.

R7. `filter` mode (default) verifies before replying.
- Without a certificate, `content` is the report's `verified_text` (the supported sentences).
- With a certificate, `content` is the text released by `Enforcer::apply` (the sentences at or above the certificate threshold).
- If that text is empty, `content` is the abstention line `I could not verify an answer to this from the provided sources.`
- The upstream is always called with `stream: false`.
- A client that asked to stream gets one content chunk, then a chunk with `finish_reason`, then the usage chunk if `stream_options.include_usage` was set, then the `lumen` chunk (below), then `data: [DONE]`.
- Non-streaming responses carry `lumen` as a top-level field.

R8. `annotate` mode passes the upstream tokens through as they arrive and keeps the text.
- When the upstream finishes, the proxy verifies the text. It then sends the upstream's own finish chunk, the usage chunk if any, the `lumen` chunk, and `data: [DONE]`, in that order. The upstream's `[DONE]` is held back until the `lumen` chunk has been sent.
- Annotate streams send the header `X-Lumen-Status: pending`, because headers leave before the verdict exists. The final status is in the `lumen` chunk.
- Non-streaming annotate requests return the upstream content unchanged, plus `lumen`, with the final status in the header.

R9. The `lumen` chunk is `{"id", "object": "chat.completion.chunk", "created", "model", "choices": [], "lumen": {...}}`. Empty `choices` is the same shape as the OpenAI usage chunk, which the SDK accepts. The `lumen` object is:

```
{"status": "verified"|"unverified"|"provisional"|"abstained",
 "reason"?: string, "mode": "filter"|"annotate",
 "evidence": {"tool": n, "system": n, "context": n, "user": n, "passages": n, "dropped": n},
 "report"?: Report, "warnings": [string]}
```

Status rules, decided after verification ran:

| Mode | `verified` | `abstained` | `provisional` |
|---|---|---|---|
| filter, no certificate | `verified_text` is not empty | `verified_text` is empty (the abstention line is sent) | never |
| filter, certificate | the certificate-released text is not empty and the model matched | released text is empty | the model did not match (see Certificate enforcement) |
| annotate, no certificate | at least one sentence is `supported` | no sentence is `supported` (the text was still sent) | never |
| annotate, certificate | at least one sentence is released by the threshold and the model matched | none is released | the model did not match |

`unverified` means verification did not run (R5 and the error cases), and `reason` says why. Per-sentence verdicts are always in `report`. Every response from the proxy carries `X-Lumen-Status`. A problem response from the proxy itself carries `X-Lumen-Status: error`. Test: `status_follows_the_table` (one case per cell).

R10. `lumen proxy check [--request FILE] [--evidence RULE]` reads one chat request from the file or from stdin. It applies the evidence rule and the request-side pass-through rules, then prints the sources found per kind, the passages with their ids and lengths, the dropped count, and any pass-through reason. It does not call the upstream or load a model. Exit codes:
- 0: evidence found.
- 10: no evidence.
- 11: a request-side pass-through reason applies.
- 2: bad input (`INPUT_ERROR`, as in `lumen verify`).

`no_evidence` is the last request-side reason checked, so a request that has no evidence and also another reason (say `n_gt_1`) reports that other reason and exits 11; 10 means the evidence is the only thing missing. stdout is one JSON object `{"verify", "reason", "evidence": {tool, system, context, user, passages, dropped}, "passages": [{"id", "chars"}]}`. `--evidence RULE` arrives with the evidence rule grammar in slice 3; until then the default rule applies. Test: `proxy_check_exit_codes`.

R11. Routes. Paths match exactly: no trailing slash, no `//`, no percent-decoding of `/`.
- `POST /v1/chat/completions` is verified.
- `GET /v1/models` is forwarded per R3.
- `GET /healthz` returns 200 `ok` with no token, but it still passes the Host and Origin checks.
- A known path with another method returns 405 `proxy/unsupported-route` with an `Allow` header.
- Every other path returns 404 `proxy/unsupported-route` as RFC 7807 problem details.
- Test: `routes_match_exactly` (`/v1/chat/completions/`, `//v1/models`, `GET /v1/chat/completions`).

R12. Concurrency.
- **Admission.** A chat request takes an admission slot after the gate and body parse, before anything is sent upstream. There are `--verify-permits + --max-queue` slots (defaults 2 + 16). The slot is held until the response, or the stream, has ended. With no free slot, the proxy returns 503 `proxy/busy` with `Retry-After: 1` and sends nothing upstream. Upstream calls therefore count against the bound.
- **Verification** runs under a separate semaphore of `--verify-permits` permits, taken after the upstream answer is in. The engine's `verify_permits` is not shared, because the proxy is a separate process. Waiting for a permit counts against the R13 deadline; past it, the reply is the upstream answer marked `unverified` with reason `verify_timeout`.
- The verifier runs in `spawn_blocking`. Once it has started it is not cancelled.
- `ProxyState` holds two atomics, `verified` (verifications started) and `admitted` (slots in use), read by tests through a `cfg(test)`-free accessor on the state. They are not exposed over HTTP.

R13. Limits.
- Request body: at most 2 MiB (413 `proxy/body-too-large`).
- Upstream response: at most `--max-response-bytes` (default 4 MiB) for both buffered and streamed text. Past that the proxy stops reading and returns 502 `proxy/upstream-too-large`, or, mid-stream, ends with an `unverified` `lumen` chunk whose reason is `upstream_too_large`.
- A total deadline of `--upstream-timeout-s` (default 120) covers the whole upstream exchange, streams included. Past it: 504 `proxy/upstream-timeout`, or mid-stream an `unverified` chunk whose reason is `upstream_timeout`.
- A relayed stream that fails (an upstream error event, bytes that are not JSON, a dropped connection, a limit above) always ends with an `unverified` `lumen` chunk and `[DONE]`. This wins over R5: a request-side pass-through stream, which otherwise has no `lumen` chunk, gets one carrying the R13 reason, and the `no_evidence` line is not appended to a reply that broke off. Test: `proxy_failed_relay_ends_with_a_lumen_chunk`.

R14. Forwarded body. The client JSON is copied as is, with these changes only:
- `model` is set to `--model` when pinned.
- `stream` is set per mode: `false` in filter mode for verified requests, `true` for annotate streams, and the client's value for request-side pass-through.
- When the proxy forces `stream: false`, `stream_options` is removed (OpenAI rejects it on a non-streaming call). The usage the client asked for is then taken from the non-streaming `usage` field and sent as the usage chunk.
- On an annotate stream, `stream_options.include_usage` is passed as the client set it.
- Every other field (`n`, `logprobs`, `store`, `user`, `tools`, …) is forwarded unchanged.
- Test: `filter_drops_stream_options` (a streaming client with `include_usage` in filter mode; the mock rejects `stream_options` with `stream: false` the way OpenAI does, and the client still gets its usage chunk).

## Evidence grammar (R4)

Input is the request's `messages`. A message `content` is a string, or an array of parts whose `text` fields are joined with `\n`.

- `tool` source: every message with role `tool`, or the legacy `function`. One source per message.
- `system` source: every message with role `system` or `developer`. One source per message.
- `context` sources come from the last `user` message, in two steps:
  1. Tags. A case-insensitive opening tag `<NAME>` or `<NAME attr…>`, where NAME is `context`, `documents`, `document`, `sources` or `source`, runs to its matching case-insensitive `</NAME>`. Nesting depth is counted per NAME. Only the outermost block becomes a source; inner tags stay inside it as text. Scanning resumes after the close. An opening tag with no close is plain text.
  2. Headings, in the text outside the tag blocks. A line whose trimmed text equals `context:` or `sources:` (case-insensitive) starts a source. The source runs to the first later line whose trimmed text starts with `question:` (case-insensitive), or to the end of the message. Blank lines inside it are kept.
- `user` source (only when the rule names it): the whole last user message.
- `all`: every message that is not from the assistant, one source each, with kind `tool`, `system` or `user` by role.

Source ids are `<kind>:<k>`, where k is the 1-based position of that source among the sources of its kind, in message order. Each source is split into passages of at most 1200 characters, on blank lines first, then on sentence ends, then hard at 1200. Passage ids are `<kind>:<k>.<p>`, and the passage `source` is `<kind>:<k>`.

Selection. If there are more than 64 passages (`Limits::default().max_passages`), the proxy keeps the 64 with the most overlap with the answer, breaking ties by order. Overlap is the number of distinct answer tokens that appear in the passage, where a token is a lowercased run of Unicode alphanumerics, with no stoplist. The kept passages stay in their original order. A cut adds the warning `evidence truncated: kept 64 of N passages` and sets `evidence.dropped`.

- **Deviation from roadmap §4.4.** The roadmap selects with the engine's retrieval, but the proxy has no index over request text. Overlap is used instead. A passage that contradicts the answer shares its words (only a number or entity differs), so overlap keeps it. A constructed test checks this.
- **System prompts count as evidence by default, on purpose** (the roadmap lists them). A system prompt that states a fact supports an answer that repeats it. The first section of the proxy docs says so and shows `--evidence tool,context` for prompts that hold instructions only.
- **Context in the user message is user-controlled by definition.** The proxy checks that the answer follows from the evidence, not that the evidence is true (S11).

## Threat model

Each row is a test in `crates/lumen-server/tests/proxy.rs` unless named otherwise.

| # | Threat | Control | Test |
|---|---|---|---|
| S1 | Another local user or a web page calls the proxy and spends the upstream key | Token required on every route except `/healthz`. Accepted only as `Authorization: <scheme> <token>` where the scheme equals `Bearer` case-insensitively and exactly one space follows; the `api-key` header and query parameters are ignored. Constant-time compare | `rejects_missing_and_wrong_token` (no header, wrong token, token in `api-key`, token in `?key=`, `Basic` scheme, `bearer` accepted, two spaces refused) |
| S2 | The token is weak, lost or leaks | Sources in order: `--token-file`, then `LUMEN_PROXY_TOKEN`, then `<data>/proxy.token`, created on first start with 32 random bytes in hex. A token shorter than 32 characters after trimming is refused at startup. On Unix the file is created with mode 0600 in one `open` call (no chmod race). On Windows it inherits the folder ACL; when the token file is not under `%USERPROFILE%`, startup prints a warning that other users may read it. Every start prints the token file path; the token itself is printed only when it is created. `lumen proxy token` prints it on stdout (the path goes to stderr), and `lumen proxy token --rotate` writes a new one through a `.new` file renamed over the old. Rotation is refused when `LUMEN_PROXY_TOKEN` is set and no `--token-file` is given, because the variable would still win at the next start | `token_is_generated_once_and_reused`, `token_sources_in_order`, `rejects_short_token` (in `proxy_s2_requires_the_token`), `trailing_newline_in_token_file_is_trimmed`, `rotate_replaces_the_token`, `proxy_token_prints_and_rotates`, `token_file_is_owner_only` (`cfg(unix)`), `warns_on_token_outside_profile` (a pure path check, runs on every platform) |
| S3 | DNS rebinding: a page on `evil.test` resolves to 127.0.0.1 | Exactly one `Host` header. After stripping one `:port` (IPv6 inside brackets), it must equal, case-insensitively and exactly, `127.0.0.1`, `localhost` or `[::1]`, or a name from `--allow-host`. Missing, repeated or malformed Host, userinfo, trailing dots and wildcards are rejected (421 `proxy/host-not-allowed`). `--allow-host` takes exact names only | `rejects_foreign_host_header`, table-driven: `evil.test`, `localhost.evil.test`, `127.0.0.1.evil.test`, `localhost.`, `LOCALHOST:7702` (allowed), `[::1]:7702` (allowed), `user@localhost`, empty, two headers, `*.local` as `--allow-host` (startup refusal) |
| S4 | CSRF from a browser tab | A request with an `Origin` header gets 403 `proxy/origin-not-allowed` unless the exact origin is in `--allow-origin`. `Origin: null` is always refused. No CORS headers are ever sent. Host and Origin are checked before the token, on every route including `/healthz` | `rejects_browser_origin` (foreign origin, `null`, allowed origin), `healthz_checks_host_and_origin` |
| S5 | The proxy listens on all interfaces by accident | Default host `LUMEN_HOST`, else 127.0.0.1. A non-loopback host needs `--expose` and at least one `--allow-host`, or startup fails, and the error names where the host came from (`--host` or `LUMEN_HOST`). `lumen serve` is unchanged in 10a: it keeps its current flags and also reads `LUMEN_HOST` | `refuses_non_loopback_without_expose` (asserts the source in the message for both), `expose_requires_allow_host` |
| S6 | SSRF: the client picks where the key goes | The upstream URL is fixed at startup. URLs with userinfo are refused. Plain `http` is refused unless the host is loopback or `--allow-insecure-upstream` is given. `model` is the only request field that names anything, and `--allow-model` can restrict it (400 `proxy/model-not-allowed`). reqwest's environment proxy support is off (`no_proxy()`), so the key goes only to the upstream host | `upstream_is_fixed`, `rejects_upstream_userinfo`, `rejects_plain_http_upstream`, `rejects_model_outside_allowlist` |
| S7 | A redirect carries the upstream key to another host | `redirect::Policy::none()`; any 3xx becomes 502 `proxy/upstream-redirect` | `never_follows_upstream_redirect` |
| S8 | Client headers reach the upstream, or upstream headers reach the client | Upstream requests are built from a fresh header map: content-type, accept, the upstream auth header and the user agent. Responses carry only `content-type`, `x-request-id` and `retry-after` from the upstream, plus the proxy's own `X-Lumen-*` | `client_authorization_is_not_forwarded`, `upstream_headers_are_filtered` (`Set-Cookie`, `Location`, `x-secret` dropped) |
| S9 | Secrets or text appear in logs, or the key is echoed back | Log lines carry route, status, model, evidence counts, timings and the upstream as scheme and host only. Bodies are never logged at any level, and 1.0 has no flag to log them. Upstream error bodies have every occurrence of the upstream key, raw and JSON-escaped, replaced with `[redacted]` before they are forwarded. With no upstream key, nothing is scrubbed. Truncated keys that providers echo (`sk-...abcd`) carry no usable secret and are left alone | `logs_never_contain_secrets`: captures every tracing level and searches for canaries planted in the token, the upstream key, the evidence, the answer and an upstream 401 body that quotes the key; also asserts the forwarded 401 body has no key, and that with no key the body is forwarded byte-identical |
| S10 | Upstream key equals the proxy token, or is read from `OPENAI_API_KEY` | Refused at startup, after trimming | `refuses_shared_secret`, `refuses_openai_api_key_as_upstream_env` |
| S11 | Evidence is attacker-controlled (a tool returns a poisoned page, a user pastes false context) | Documented: the proxy checks entailment from the evidence, not truth. The first section of the proxy docs says so and shows `--evidence tool,context` | `proxy_docs_state_evidence_is_untrusted`: a static test that the proxy docs page contains the sentence "checks that the answer follows from the evidence, not that the evidence is true" and the `--evidence tool,context` example |
| S12 | Oversized bodies, responses or endless streams exhaust memory or spend | R13 limits and deadline. When the client disconnects before verification has started, the upstream request is dropped and verification is skipped; a verifier that has started runs to the end and its result is discarded | `rejects_oversized_body`, `caps_upstream_response`, `stream_deadline_ends_with_unverified`, `client_disconnect_cancels_upstream` (the mock streams slowly, the client drops mid-stream, the `verified` atomic of R12 is unchanged, `admitted` returns to 0 and the mock sees the connection close) |
| S13 | The container image binds 0.0.0.0 and publishes it to the network | `deploy/Dockerfile` sets `ENV LUMEN_HOST=0.0.0.0` (needed inside the container) and its CMD no longer hard-codes `--host`. Every `ports` entry in `deploy/docker-compose.yml` must start with `127.0.0.1:`, and every `docker run -p` example in `README.md` and `docs/` must publish as `-p 127.0.0.1:N:N`. **Deviation from the roadmap** ("binds to localhost unless told otherwise"): inside a container the process must bind 0.0.0.0 to be reachable at all, so the loopback rule moves to the publish side. The proxy service and the TLS recipe are 10b | `compose_publishes_loopback_only` (static test over the compose file, the Dockerfile CMD, and `-p` examples in README and docs) |
| S14 | Load from many clients turns into 503s or CPU oversubscription | R12 queue and permits | `queues_then_sheds_load`: 2 permits and a queue of 1 with a slow verifier stub; 3 concurrent requests succeed, the 4th gets 503 with `Retry-After` |

A Unix socket listener is optional in the roadmap and is left out of 1.0. So are corporate CA bundles and outbound HTTP proxies: reqwest uses its bundled roots and makes no proxy hop. The docs list these as not supported yet.

**SDK test** (`python/tests/test_proxy_sdk.py`).
- Starts `lumen mock-llm` and `lumen proxy`. The proxy and the client share one environment with all three variables set, as the roadmap asks: `LUMEN_PROXY_TOKEN` (the token the test generates), `OPENAI_API_KEY` equal to it, and `LUMEN_UPSTREAM_API_KEY` set to a different value. `OPENAI_BASE_URL` points at the proxy.
- Asserts the mock saw only the upstream key, which catches a proxy that reads `OPENAI_API_KEY` as its upstream key.
- Calls the unmodified `openai` client with and without streaming, in both modes.
- Asserts the verified text, `lumen.status`, the chunk order, and that the mock never saw the proxy token.
- Is skipped, with the reason, when no built `lumen` binary is found, and runs in CI after the Rust build.

## Certificate enforcement

`--certificate FILE` binds the proxy to one upstream model id. `--assurance` selects the verifier as usual, and `Enforcer::check_assurance` refuses a mismatch with the certificate, as in `lumen verify`.

Without `--certificate`, the proxy runs uncertified at any assurance (`standard`, `high` or `exact`) and `report.certificate` is absent. This is deliberate: the roadmap's refusal applies to certificate presets, and `--assurance high` alone is the cascade verifier, not a certificate claim. Test: `uncertified_runs_at_any_assurance`.

- `CertificateFile` gets `generator: Option<String>` with `serde(default, skip_serializing_if = "Option::is_none")`. A file without it serialises and hashes byte-identical to today.
- `lumen certify issue RUN --generator ID` writes the field before hashing, and `lumen certify status` shows it.
- **One-way change.** `CertificateFile` has `deny_unknown_fields`, so binaries older than 10a refuse files that carry `generator`. A generator cannot be added to an existing certificate in place, because it changes `certificate_sha256`. The user reruns `lumen certify issue` on the same run directory with `--generator`, which needs no new labels, only the user's word that the labelled answers came from that model. The docs and the devlog say this.
- Startup with `--certificate` fails, exit 5 (`CERTIFICATE_REFUSED`), if any of these hold:
  - the file has no `generator`;
  - `Enforcer::new` refuses the running verifier binding;
  - `--model` is missing;
  - `--model` differs from `generator` by exact string compare. The certificate is for a dated id, so the pin is the dated id.
- **Model pin.** With `--model ID`, the proxy sends `ID` upstream whatever the client sent. If the client sent another model, `lumen.warnings` gets `request model X was replaced by the pinned model ID`. Clients work unmodified, and the certificate decides the model.
- **Response check.** The upstream response's `model` must equal `generator` exactly. On a mismatch (an upstream that maps a dated id to another snapshot), `--on-model-mismatch provisional|block` decides (default `provisional`):
  - `provisional`: `lumen.status = "provisional"`, `report.certificate.released = false`, and the warning `upstream answered with model X; the certificate covers Y; release is provisional`. In `filter` mode, `content` is the uncertified supported text (`verified_text` before certificate release), followed by the visible line `\n\n[lumen: provisional, answered by X, the certificate covers Y]`. In streaming `annotate` mode, the same line is sent as one last content delta before the finish chunk. In non-streaming `annotate` mode, it is appended to the unchanged upstream content. The text is never presented as certified.
  - `block`: 502 `proxy/model-mismatch` in `filter` mode and in non-streaming `annotate` mode, where nothing has been sent yet. In streaming `annotate` mode, where text has already been sent, it acts as `provisional` and adds the warning `block requested but text was already streamed`.
- The proxy has no monitor in 1.0, so `Enforcer::apply` is called with `watch = None`.

Tests:
- `certificate_without_generator_round_trips` (read, write, byte-identical, same digest).
- `refuses_certificate_without_generator`.
- `refuses_model_pin_that_differs`.
- `pinned_model_replaces_request_model`.
- `model_mismatch_is_provisional_and_visible` (filter and annotate).
- `model_mismatch_blocks_when_asked` (filter, non-streaming annotate, streaming annotate).
- `certified_release_uses_threshold`.

The mock gets `--reply-model ID`, which answers with a fixed `model` so tests can simulate the alias pair `gpt-4o` → `gpt-4o-2024-08-06`.

## Streaming

The upstream stream goes through an incremental parser that follows the WHATWG event-stream rules: lines end in CRLF, LF or CR; an empty line ends an event; `data:` with or without one following space is a data line; several `data:` lines of one event are joined with `\n`; other fields (`event:`, `id:`, `retry:`) are ignored. Test: `sse_parser_follows_event_stream_rules` (CRLF, CR, `data:` with no space, a two-line `data:` event, an event split across reads).
- Comment lines (`:`) and keep-alives are dropped.
- `data: [DONE]` ends the stream. Anything after the first `[DONE]` is ignored.
- If the stream ends with no `[DONE]`, it counts as done.
- Only `choices[0]` text is kept, because `n > 1` is passed through earlier.
- A `tool_calls` delta switches the stream to `unverified` with reason `tool_calls`, and the stream keeps passing through.
- `finish_reason: "length"` still verifies, and adds the warning `upstream stopped at its length limit; the last sentence may be cut`.
- An upstream error mid-stream ends with an `unverified` `lumen` chunk whose reason is `upstream_error`, then `[DONE]`.
- An upstream event that carries both `delta.content` and `finish_reason` is split: its content is relayed as a content chunk at once, and the finish part is held back for the R8 tail.
- In filter mode, the first chunk sent to a streaming client carries `delta.role: "assistant"` together with the content.

Tests:
- `sse_parser_handles_one_byte_at_a_time`.
- `sse_parser_ignores_comments_and_second_done`.
- `stream_without_done_still_finishes`.
- `annotate_chunk_order_with_usage`.
- `length_finish_adds_warning`.
- `tool_call_delta_marks_unverified`.
- `combined_content_and_finish_is_split`.
- `filter_stream_starts_with_role`.

## Design

### Files

- `crates/lumen-server/src/proxy/mod.rs`: `ProxyConfig`, `ProxyState`, `router(state) -> Router`.
- `proxy/gate.rs`: Host, Origin and token middleware, body limit.
- `proxy/evidence.rs`: the R4 grammar; `collect(&messages, &Rule) -> Evidence`; `select(answer, limit)`.
- `proxy/sse.rs`: the incremental SSE parser.
- `proxy/upstream.rs`: `Upstream { url, kind, key, client }` with `chat(body, stream)` and `models()`; header filtering; key scrubbing.
- `proxy/handler.rs`: chat handler, filter and annotate paths, the `lumen` chunk, certificate application.
- `proxy/error.rs`: `ProxyError` (`thiserror`) mapped to RFC 7807 with `proxy/*` kinds. It reuses `api::error`'s problem rendering.
- `crates/lumen-cli/src/proxy.rs`: flags, token file, startup checks, `proxy check`, `proxy token`. It reuses `verify.rs`'s model opening and exit codes, made `pub(crate)`.

`reqwest` moves from a dev-dependency to a dependency of `lumen-server`; it is already in the workspace and the lock. No new crates are added. The token compare uses an XOR fold over equal-length bytes, with a length check first; the length of a fixed-size token is not a secret.

Verification uses `lumen_verify::Checker` with the same `Request` shape as `/v1/verify`: `passages` from R4 (as `PassageInput::Passage` with `id` and `source`), `answer` from the upstream, `question` from the last user message without its context blocks, and `options.assurance` from the flag.

### Data flow (filter)

1. Gate: Host, Origin, token, body size.
2. Parse the body. Decide the request-side pass-through reasons and the model allowlist. Rewrite `model` if pinned.
3. Collect evidence. If there is none: `block` → 422; `pass` → forward and mark.
4. Wait for a queue slot (or 503). Forward with `stream: false`.
5. A response with tool calls or empty content is returned with its content unchanged and marked.
6. Take a permit, verify, apply the certificate, compare `model`.
7. Replace `choices[0].message.content`, add `lumen`, set the headers. Wrap the result as SSE if the client asked to stream.

### Data flow (annotate, streaming)

Forward with `stream: true`. Pass each parsed event through and append `delta.content` to a buffer of at most `--max-response-bytes`. At the end, take a permit, verify, and send the tail in the R8 order.

### Mock upstream

`lumen mock-llm` gets:
- `--generation-ms N`: a fixed delay before a non-streaming reply; for a streaming reply, N spread evenly over the words.
- `--reply-model ID`.
- `--reply-file PATH`: a fixed answer, used by T11 to set the sentence count.

## T11 measurement

`benchmarks/proxy-latency/run.py` uses only the stdlib (`http.client`, `subprocess`, `time`).

Workload, fixed in the file:
- 8 passages of about 800 characters each inside `<sources>` in the user message.
- Answers of 5, 20 and 60 sentences, built from those passages and served by the mock with `--reply-file`.
- `--generation-ms 2000`.

For each answer size, after 3 warm-ups, 30 requests each go to:
1. the mock directly;
2. the proxy in `filter` mode, non-streaming (total time);
3. the proxy in `annotate` mode, streaming (time to first byte, and total).

Filter streaming is not measured separately, because its first byte comes only after verification, so it equals the total.

`results.md` records p50 and p95 per case, and the time the proxy adds (proxy minus direct) per case. It also records:
- the machine;
- the verifier backend and its sha;
- verifier threads;
- the proxy's peak working set;
- the date.

The ledger row is labelled "mock upstream, lite profile, CPU, N sentences", one row per size. The roadmap hope (added p95 < 1.5 s at 5 sentences) goes in the row's criterion field, and the row says met or missed. It is run once, after review.

## Edge cases

- An upstream 4xx/5xx is passed back with its status and its JSON body (key scrubbed). A body that is not JSON becomes 502 `proxy/upstream-error`.
- Upstream unreachable: 502 `proxy/upstream-unreachable`.
- The verifier model is not downloaded: startup fails with the same message and exit code 3 as `lumen verify`.
- A verifier error or timeout during a request fails open in both modes: the upstream answer is returned as it came (filter mode does not replace it), marked `unverified` with reason `verify_error` or `verify_timeout`. A `verify_error` carries the error kind as a warning (`verify/invalid-request`, `verify/does-not-fit`, `verify/unavailable`, `verify/panicked`). It is never dropped silently.
- The answer is over `max_sentences` (200) or `max_bytes`: `unverified` with reason `answer_too_large` and the warning `verify/too-large`. Test: `proxy_verifier_failure_fails_open_as_unverified`.

## Compatibility

- The engine server's `/v1/chat/completions` is untouched. The proxy is a separate router, process and port.
- `CertificateFile` gains one optional field. Older files keep their bytes and digest; newer files with `generator` are refused by older binaries (one-way, documented).
- The verdict-regression freeze: the proxy calls the same checker with the same options. `freeze_case_through_proxy` feeds frozen cases through the proxy evidence path with their passages in `<sources>`. It asserts the same verdicts as `/v1/verify` with the same passages. The frozen set is read only; nothing is tuned on it.
- `lumen serve` reads `LUMEN_HOST` as its `--host` default. With the variable unset, nothing changes.

## Acceptance

1. Every threat test S1–S14 passes on Windows. `cfg(unix)` tests run in Linux CI.
2. The SDK test passes with streaming and non-streaming calls in both modes.
3. The no-evidence `pass` and `block` tests pass. Grammar fixture tests cover every R4 branch (tags with attributes, nested, unclosed, mixed case; headings with and without `Question:`; numbering; selection and the dropped warning; the contradicting passage being kept).
4. The certificate tests listed above pass.
5. `lumen proxy check` prints evidence for each default source and returns each exit code in a test.
6. T11 is measured and registered with its type and labels.
7. `cargo test`, `clippy -D warnings`, `fmt` and the verdict freeze are green.

## Ambiguities resolved

- The roadmap calls the token "replaceable": env var, file flag and `proxy token --rotate`.
- Azure: the `api-key` header against the deployment URL given, with no URL rewriting and no `/models`.
- "Context blocks inside the user message": the grammar above. `lumen proxy check` shows what was found.
- Evidence selection uses overlap, not engine retrieval (stated deviation).
- `/v1/embeddings` and other routes are not forwarded in 1.0, which keeps the SSRF surface small.
- The roadmap's "certified and high refuse to start": read as certificate presets; any `--certificate` binds the model, and no certificate means an uncertified proxy at any assurance.
- The container binds 0.0.0.0 inside, and the loopback rule applies to what is published (S13).
