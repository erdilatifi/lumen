# OpenAI proxy

`lumen proxy` sits between an OpenAI-compatible client and its model. The client changes only its base URL and key.

## What it checks

The answer the upstream model returns, against the passages sent in the request as a system message or tool results and, with `--collection`, the passages the proxy retrieves from your collections.

## Input

An OpenAI chat-completions request to `http://127.0.0.1:7702/v1`, authenticated with the token from `lumen proxy token`. The upstream key is read from `LUMEN_UPSTREAM_API_KEY`.

## Output

`--mode filter` (the default) returns only the supported sentences. `--mode annotate` streams the upstream text unchanged and sends the report in a last chunk. Every reply carries a `lumen` object with the report.

## Retrieval and feedback

`--collection NAME` makes the proxy search your collections before it calls the model and cite what it used; every checked reply carries `X-Lumen-Trace`, and `POST /v1/feedback` with `confirm` or `dispute` per claim feeds the review queue. See [Search your own documents](../proxy.md#search-your-own-documents) and [Feedback](../proxy.md#feedback).

## Presets

`--assurance standard|high|exact` and `--certificate <file>`, as on the command line. See [Paths](index.md#presets).

## Status codes

The header `X-Lumen-Status` is set on every reply.

| Status | Meaning |
|---|---|
| `verified` | At least one sentence is supported |
| `abstained` | No sentence is supported |
| `unverified` | Verification did not run; `X-Lumen-Reason` says why |
| `provisional` | The upstream answered with a model the certificate does not cover |

Tool calls, JSON output, `n > 1`, non-text parts, empty answers and requests with no evidence pass through as `unverified`.

## Limits

- The added latency grows with answer length; it is measured against a mock upstream in [claim 66](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-66) and [claim 68](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-68) (measured).
- The proxy listens on loopback only.

## Ledger rows

[38](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-38), [50](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-50), [66](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-66), [67](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-67), [68](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md#claim-68).

Start with [Quickstart: OpenAI proxy](../quickstart/proxy.md). Modes, evidence rules and streaming are on the [verifying proxy page](../proxy.md).
