# Verifying proxy

`lumen proxy` sits between an OpenAI-compatible client and its model. It forwards each chat request, checks every sentence of the answer against the evidence found in that request, and either returns only the supported sentences or passes the answer through with a report.

## What the proxy checks, and what it does not

The proxy checks that the answer follows from the evidence, not that the evidence is true. Evidence is whatever the request carries (tool results, system prompts and context blocks in the user message) and, with `--collection`, the passages the proxy retrieves from your collections. A tool that returns a poisoned page, or a user who pastes false context, produces evidence the proxy will accept. An answer that repeats it is reported as supported.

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

## Search your own documents

By default the proxy checks an answer only against what the request carries. With `--collection NAME` it also searches your Lumen collections for every request, before the upstream is called:

```sh
lumen ingest ./handbook --collection handbook
lumen proxy --upstream https://api.openai.com/v1 --collection handbook
```

For each chat request the proxy takes the last user message, runs the same hybrid search and re-ranker as `lumen ask` on the collection, and adds the best passages to that message as a `<context>` block that numbers each source (`[1] deploys.md`). The model is asked to cite them as `[n]`. The same passages join the request's own evidence under the `--evidence` rule, so the answer is checked against both. The client's code does not change.

| Flag | Config key | Default | Meaning |
|---|---|---|---|
| `--collection NAME` (repeatable, or comma list) | `proxy.collections` | none | collections searched for every request |
| `--max-passages N` | `proxy.max_passages` | 5 | most passages added to a request |
| `--budget-tokens N` | `proxy.budget_tokens` | 1500 | token budget for the added passages |
| `--on-not-found pass\|answer` | `proxy.on_not_found` | `pass` | what to do when nothing relevant is found, see below |

A request can choose its own collections with the header `X-Lumen-Collections: handbook,runbooks` or `metadata: {"lumen_collections": "handbook"}`. `none` turns search off for that request. The `lumen_collections` key is removed from `metadata` before the request goes upstream. An unknown collection is a 400 that names it; a proxy started without `--collection` answers 400 to such a request.

The collection's policy decides whether its text may leave the machine. A `local_only` collection is refused, at start and per request, when `--upstream` is not on this machine; a `no_llm` collection is never used. Allow a hosted model with `lumen ingest PATH --collection NAME --policy remote_allowed`.

With `generation.scrub_instructions = true` in the pipeline, instruction-like sentences are removed from retrieved passages before they reach the model or the checker, a matching file name or address is left out of the passage's header, and a passage with no text left is not added. `lumen.sources` and the footer still name the document. Evidence that the request itself carries is forwarded unchanged.

### Citations

Every reply that used retrieval lists its sources in `lumen.sources`: `id`, `collection`, `document_id`, `uri`, `title`, `revision`, `start`, `end` (character offsets in the document) and `score`. `lumen.collections` names the collections searched, and `lumen.evidence.retrieved` counts the passages added. In `--mode annotate` the text also ends with a footer:

```
[lumen: sources]
[1] deploys.md
```

A stream carries the same `lumen` object in its last chunk and the footer as a last content chunk.

### When nothing is found

If the search finds nothing relevant, the passages are not added and the request goes on with the evidence it carries. With none, the `--no-evidence` rule applies: `pass` forwards it marked `X-Lumen-Status: unverified`, `X-Lumen-Reason: no_evidence` and a warning that names the collections searched; `block` answers 422. A reply is never marked `verified` without evidence.

`--on-not-found answer` goes further: when the search finds nothing relevant and the request brings no evidence of its own, the proxy answers `The retrieved evidence is too weak to answer this question.` (or `The documents do not mention X.`), the same words `lumen ask` uses, with `X-Lumen-Status: abstained` and `X-Lumen-Reason: not_found`. The upstream is not called, so it cannot guess. This works for streaming and non-streaming requests.

## Feedback

Every reply whose evidence was checked carries a trace id, in the header `X-Lumen-Trace` and in `lumen.trace_id`. The proxy has stored one claim per checked sentence under that id, numbered from 0 in the order of the answer. The app can tell the proxy which claims were right:

```sh
curl -sS http://127.0.0.1:7702/v1/feedback \
  -H "authorization: Bearer $OPENAI_API_KEY" -H 'content-type: application/json' \
  -d '{"trace_id": "'"$TRACE"'", "claims": [{"index": 0, "verdict": "confirm"}, {"index": 1, "verdict": "dispute"}]}'
```

`verdict` is `confirm` or `dispute`; a claim is named by `index` or by `claim_id`. A reply of `201` lists what was recorded. The feedback is written next to the claim in `<data>/lumen.db`: a dispute also queues the claim for review (it raises its sampling probability and adds a `nominated` signal), a confirmation is kept as a signal. The same body works on the API server at `POST /v1/feedback/claims`, where the API key's role and groups decide whether the trace is visible; the older `POST /v1/feedback` still takes a verdict for a whole trace.

A trace exists only when the reply carried evidence and `learning.capture_verify` is on. Without capture the proxy answers `409` to feedback and sends no trace id. An unknown trace or claim is a 404, a bad verdict a 400, and a wrong token a 401.

The Python helper is in `lumen-verify`, the TypeScript one in `sdk/typescript`:

```python
from lumen_verify import dispute

raw = client.chat.completions.with_raw_response.create(model="gpt-4o", messages=messages)
dispute(raw.headers["X-Lumen-Trace"], 1)
```

```js
import { dispute } from "@lumen/proxy";

const reply = await (await fetch(`${base}/chat/completions`, init)).json();
await dispute(reply, [1]);
```

Both read `OPENAI_BASE_URL` and `OPENAI_API_KEY` unless given `base_url` and `token`. `examples/proxy-retrieval/run.sh` runs the curl, Python and Node versions against a mock upstream and checks the result.

## When the proxy does not verify

These requests pass through unchanged, marked `X-Lumen-Status: unverified` with `X-Lumen-Reason`: tool calls (`tool_calls`), JSON output (`structured_output`), `n > 1` (`n_gt_1`), non-text parts (`images`), an empty answer (`empty_answer`), and a request with no evidence (`no_evidence`).

A streamed reply that fails part way is also `unverified`, and its `lumen` chunk carries a warning that names the cause and the fix: the upstream reply grew past `--max-response-bytes` (`upstream_too_large`), it ran past `--timeout` (`upstream_timeout`), it sent an error event or broke the connection (`upstream_error`), or it ended before `[DONE]` without a finish reason (`upstream_cut`). See [Troubleshooting](troubleshooting.md#stream-cut).

With no evidence, `--no-evidence pass` (the default) forwards the request and appends `[lumen: unverified, no evidence found in the request]` to the answer. `--no-evidence block` answers 422 and sends nothing upstream. With `--collection` set, the search runs first and this rule applies to what is left.

## Certificates

`--certificate FILE --model ID` binds the proxy to one upstream model. The certificate must name that model as its `generator`; issue it with `lumen certify issue RUN --generator ID`. Every request is sent with the pinned model. If the upstream answers with another model, `--on-model-mismatch provisional` (the default) marks the reply provisional with a visible line, and `block` answers 502 when nothing has been sent yet.

## Network

The proxy binds to loopback unless `--host` names another address together with `--expose` and `--allow-host NAME` for each Host header to accept. Browser origins need `--allow-origin`. A plain-http upstream that is not loopback needs `--allow-insecure-upstream`. `GET /healthz` answers without a token.
