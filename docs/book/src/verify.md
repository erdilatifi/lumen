# The /verify endpoint

`POST /v1/verify` takes an answer and the passages it was written from, and returns a verdict, reasons and evidence offsets for every sentence. It needs no collection, no ingest and no LLM. The route is part of `lumen serve`; the other routes are in [HTTP API, OpenAI and MCP](api.md).

## Run it with Docker

```sh
docker run --rm -p 127.0.0.1:7700:7700 -v lumen-models:/models -e LUMEN_VERIFY_OPEN=1 ghcr.io/erdilatifi/lumen:latest sh -c "lumen pull nli-deberta-v3-xsmall && exec lumen serve --port 7700"
```

The command downloads the verifier into the `lumen-models` volume, then serves. Later starts find the model in the volume. `LUMEN_VERIFY_OPEN=1` lets `/v1/verify` answer without an API key, and the port is published on loopback only, so keep both as they are on a single-user machine. On a shared host, leave the variable out and create a key with `lumen key create` ([Security model](security.md)).

The image is built from the latest release. A field added to the format after that release, such as `options.signals` after `v0.1.2`, is refused with `400` until the next one.

## Send a request

```sh
curl -H "Content-Type: application/json" \
  -d '{"format":"lumen-verify/0.1","answer":"The cache is flushed when the server stops.","passages":["The cache is flushed when the server stops."]}' \
  http://127.0.0.1:7700/v1/verify
```

The request and the report are the `lumen-verify/0.1` format, described field by field in [`docs/verify-format.md`](https://github.com/erdilatifi/lumen/blob/main/docs/verify-format.md). `passages` holds strings, or objects with an `id` and a `text`. Unknown fields are refused. Offsets count Unicode code points.

## Errors

Errors are RFC 7807 problem details with the content type `application/problem+json`; `type` names the error.

| Status | When |
| --- | --- |
| `400` | The body is not a valid `lumen-verify/0.1` request (`verify/invalid-request`). |
| `401` | The server has no `LUMEN_VERIFY_OPEN=1` and the request has no API key, or the key is unknown. |
| `403` | A cross-origin request, or a server without API keys called by a host name that is not loopback. |
| `409` | The server enforces a certificate and cannot answer this request under it. |
| `413` | Over the limit on bytes, passages or sentences (`verify/too-large`). |
| `429` | Over the rate limit. |
| `503` | The verifier model is not available, does not fit in memory, or two checks are already running. |

Limits and the behaviour under a certificate are in [Checking an answer you already have](api.md#checking-an-answer-you-already-have).

## OpenAPI schema

The schema below is the `/v1/verify` part of the document a server serves at `/openapi.json`, also available as [`verify.openapi.json`](verify.openapi.json). It is generated from the server's request and response types. CI fails when it differs from the server's, and checks real requests and responses against it.

```json
{{#include verify.openapi.json}}
```
