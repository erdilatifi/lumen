# Verifying proxy

`lumen proxy` sits between an OpenAI-compatible client and its model. It forwards each chat request, checks every sentence of the answer against the evidence found in that request, and either returns only the supported sentences or passes the answer through with a report.

## What the proxy checks, and what it does not

The proxy checks that the answer follows from the evidence, not that the evidence is true. Evidence is whatever the request carries: tool results, system prompts and context blocks in the user message. A tool that returns a poisoned page, or a user who pastes false context, produces evidence the proxy will accept. An answer that repeats it is reported as supported.

System prompts count as evidence by default, because a system prompt that states a fact supports an answer that repeats it. If your system prompts hold instructions only, leave them out:

```sh
lumen proxy --upstream https://api.openai.com/v1 --evidence tool,context
```

Choose the rule to match where your trusted text comes from. `lumen proxy check` shows what a rule finds in a request without calling the model.

## Start it

```sh
export LUMEN_UPSTREAM_API_KEY=sk-...
lumen proxy --upstream https://api.openai.com/v1
lumen proxy token
```

The proxy listens on `127.0.0.1:7702`. `lumen proxy token` prints the token clients use; it is stored in `<data>/proxy.token`, or taken from `LUMEN_PROXY_TOKEN`. `--rotate` replaces a stored token. Clients work unmodified:

```sh
export OPENAI_BASE_URL=http://127.0.0.1:7702/v1
export OPENAI_API_KEY=$(lumen proxy token)
```

The upstream key and the proxy token must differ. `--upstream-key-env NAME` reads the upstream key from another variable, but never from `OPENAI_API_KEY`, which holds the proxy token on the client side. `--kind azure` posts to the deployment URL exactly as given, with an `api-key` header.

## Evidence

`--evidence` takes a comma list. The default is `tool,system,context`.

| Kind | Where it comes from |
|---|---|
| `tool` | every `tool` (or legacy `function`) message, one source each |
| `system` | every `system` or `developer` message, one source each |
| `context` | in the last user message: blocks tagged `<context>`, `<documents>`, `<document>`, `<sources>` or `<source>`, and text under a line `Context:` or `Sources:` up to a line starting with `Question:` |
| `user` | the whole last user message |
| `all` | every message that is not from the assistant |

Each source is split into passages of at most 1200 characters, on blank lines first, then on sentence ends. Passage ids are `<kind>:<k>.<p>`, for example `context:1.2`. When there are more than 64 passages, the proxy keeps the 64 that share the most words with the answer and adds a warning.

```sh
lumen proxy check --request request.json --evidence tool,context
```

prints the sources per kind and the passages with their ids and lengths. Exit codes: 0 evidence found, 10 no evidence, 11 another reason stops verification, 2 bad input.

## Modes

`--mode filter` (the default) calls the upstream without streaming, verifies, and returns only the supported sentences. If none is supported, the reply is `I could not verify an answer to this from the provided sources.` A streaming client gets the checked text as one chunk.

Checked replies are kept locally. For each one the proxy stores the question, the answer, the evidence passages and one [claim row](configuration.md#claim-capture) per checked sentence in `<data>/lumen.db`. Nothing is sent anywhere. Unreviewed rows are deleted after `learning.retention_days` (90), and `learning.capture_verify = false` stores nothing.

`--mode annotate` streams the upstream tokens as they arrive and keeps the text. When the upstream finishes, the proxy verifies and sends one more chunk with the report before `[DONE]`.

Every reply carries a `lumen` object (a top-level field, or the last chunk of a stream with empty `choices`) and the header `X-Lumen-Status`:

| Status | Meaning |
|---|---|
| `verified` | at least one sentence is supported |
| `abstained` | no sentence is supported |
| `unverified` | verification did not run; `reason` says why |
| `provisional` | the upstream answered with a model the certificate does not cover |

The per-sentence verdicts and scores are in `lumen.report`, the same report `lumen verify` writes.

## When the proxy does not verify

These requests pass through unchanged, marked `X-Lumen-Status: unverified` with `X-Lumen-Reason`: tool calls (`tool_calls`), JSON output (`structured_output`), `n > 1` (`n_gt_1`), non-text parts (`images`), an empty answer (`empty_answer`), and a request with no evidence (`no_evidence`).

A streamed reply that fails part way is also `unverified`, and its `lumen` chunk carries a warning that names the cause and the fix: the upstream reply grew past `--max-response-bytes` (`upstream_too_large`), it ran past `--timeout` (`upstream_timeout`), it sent an error event or broke the connection (`upstream_error`), or it ended before `[DONE]` without a finish reason (`upstream_cut`). See [Troubleshooting](troubleshooting.md#stream-cut).

With no evidence, `--no-evidence pass` (the default) forwards the request and appends `[lumen: unverified, no evidence found in the request]` to the answer. `--no-evidence block` answers 422 and sends nothing upstream.

## Certificates

`--certificate FILE --model ID` binds the proxy to one upstream model. The certificate must name that model as its `generator`; issue it with `lumen certify issue RUN --generator ID`. Every request is sent with the pinned model. If the upstream answers with another model, `--on-model-mismatch provisional` (the default) marks the reply provisional with a visible line, and `block` answers 502 when nothing has been sent yet.

## Network

The proxy binds to loopback unless `--host` names another address together with `--expose` and `--allow-host NAME` for each Host header to accept. Browser origins need `--allow-origin`. A plain-http upstream that is not loopback needs `--allow-insecure-upstream`. `GET /healthz` answers without a token.
