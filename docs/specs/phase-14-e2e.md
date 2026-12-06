# Phase 14: end-to-end test and fix

## Problem

Each path into Lumen works when it is used as its own tests use it. A new user does not do that: they run the quickstart on their own operating system, forget to pull a model, work offline, pass a file with a typo, hit a slow or flaky upstream, or point the proxy at a deployment whose alias now serves another model. The examples run on Ubuntu only, the full-engine quickstart (`ingest`, `ask`, `serve`) has no script, and several failure messages name neither the setting involved nor a way out.

## Requirements

- R1. One quickstart script per path under `examples/`: `cli-verify`, `proxy-openai`, `python-check`, `github-action`, and a new `engine` script for `ingest` → `ask` → `serve`. Each runs offline against `lumen mock-llm` or with no LLM at all, needs only `bash`, `curl` and the built binary (no `jq`), and exits non-zero on any wrong result.
- R2. CI runs every quickstart script on Ubuntu, macOS and Windows (Git Bash) in the `cross-os` matrix from Phase 12.
- R3. A failure-injection matrix with one test per case. Each case produces an actionable error: the message names the cause, the setting or input involved, and one fix, either a `lumen ...` command or a link to `troubleshooting.html#<case>`.
- R4. A troubleshooting page in the guide with one anchor per case. A test checks that every anchor used in code exists on the page.
- R5. `docs/open-items.md`: the "Owner items" of the M31–M42 devlogs in one deduplicated list, each with a named blocker; items a later phase resolved are dropped with a note naming that phase.
- R6. Memory pressure is simulated through limits and injected errors only. No test allocates to exhaustion, loads a model or calls a network host.

## Failure matrix

| Case | Surface | Injection | Fix named |
| --- | --- | --- | --- |
| missing-model | `lumen verify` | empty models dir, standard assurance | `lumen pull <id>` |
| no-network | `lumen pull` | dead proxy for every HTTP(S)_PROXY var | `#no-network` (proxy vars, copy into the models dir) |
| no-network | proxy | upstream port refused | `--upstream`, `#upstream-unreachable` |
| bad-input | `lumen verify` | malformed JSONL | input path and line, `#bad-input` |
| bad-input | `lumen verify` | missing input file | `#bad-input` |
| bad-input | `lumen query` / `lumen ask` | unknown collection | `lumen ingest <path> --collection <name>`, `#bad-input` |
| bad-input | `lumen ingest` | missing path (no empty collection is left) | `#bad-input` |
| unknown-model | `lumen pull` | unknown model id | known ids listed, `#unknown-model` |
| stream-cut | proxy | `drop_after` (clean EOF before `[DONE]`) | `#stream-cut` |
| stream-cut | proxy | `fail_after` (error event) | `#stream-cut` |
| memory-pressure | proxy | `max_response_bytes` below the reply | `--max-response-bytes` |
| memory-pressure | proxy | admission slots and queue full | `--permits`, `--queue` |
| wrong-token | proxy | wrong bearer token | `LUMEN_PROXY_TOKEN`, `<data>/proxy.token` |
| wrong-token | `lumen serve` | unknown API key | `lumen key create <name>`, `#wrong-token` |
| alias-change | proxy | upstream serves another model | `--model` pin or re-certify, `#alias-change` |

## Design

- Messages stay `thiserror` variants in libraries and RFC 7807 problems at the HTTP boundary; only their text changes, plus one new reason in the proxy. Existing substrings asserted by earlier tests are kept.
- Stream cut: `relay()` treats a clean end of the upstream body before `[DONE]` and without any `finish_reason` as a failure with reason `upstream_cut`, so a truncated answer is never judged as complete. Every failed relay adds a warning to the final `lumen` chunk that names the cause and the fix.
- Tests: `crates/lumen-server/tests/failure_matrix.rs` drives the proxy in process with the mock router; `crates/lumen-cli/tests/failure_matrix.rs` drives the built binary with every proxy variable pointed at a dead port, so no case reaches the network. A shared helper asserts cause, setting and fix in each message.
- Docs: `docs/book/src/troubleshooting.md`, linked from `SUMMARY.md` after Limits.

## Review (Elephant–Goldfish)

Pass 1

- Issue: a clean upstream EOF before `[DONE]` is judged as a whole answer. Why: `Ok(None) => break` sets no failure. Scenario: an upstream restarts mid-stream; the proxy certifies a half answer as `verified`. Change: reason `upstream_cut` when no `finish_reason` was seen.
- Issue: `ask` on an unknown collection says "generation failed: not found". Why: the store error passes through the generation wrapper. Scenario: a new user skips `ingest`; the message suggests the LLM failed. Change: map to a message naming the collection and `lumen ingest`.
- Issue: proxy upstream errors say "cannot connect (origin)" only. Why: `failed()` names the cause, not the flag. Scenario: a typo in `--upstream`. Change: name `--upstream` and link `#upstream-unreachable`.

Pass 2

- Issue: `pull` offline prints the reqwest chain. Why: no hint on transport errors. Scenario: an air-gapped laptop. Change: name the URL, HTTPS_PROXY and the copy-into-models-dir route.
- Issue: the examples need `jq`. Why: `cli-verify` parses reports with it. Scenario: Git Bash on Windows has no `jq`. Change: use `grep` on the JSONL.

Pass 3

- Issue: a message test could pass on a fix that names a page anchor that does not exist. Why: anchors are strings. Scenario: the page is renamed. Change: a test collects every `troubleshooting.html#` anchor in `crates/` and checks it against the page headings.

## Tests

- The two `failure_matrix.rs` files, one test per row above.
- The anchor test in `crates/lumen-cli/tests/failure_matrix.rs`.
- The five quickstart scripts in the `cross-os` CI job.
