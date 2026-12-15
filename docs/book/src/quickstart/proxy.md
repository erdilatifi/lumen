# Quickstart: OpenAI proxy

Put the verifier between an OpenAI-compatible client and its model, with no change to the client code.

1. Download the verifier once: `lumen pull nli-deberta-v3-xsmall`.
2. Set the upstream key in `LUMEN_UPSTREAM_API_KEY` and start `lumen proxy --upstream https://api.openai.com/v1`. It listens on `127.0.0.1:7702`.
3. Point the client at it: `OPENAI_BASE_URL=http://127.0.0.1:7702/v1` and `OPENAI_API_KEY` set to the output of `lumen proxy token`.
4. Send the passages in the request, as a system message or tool results; the proxy checks the answer against them.
5. Read `X-Lumen-Status` on each reply: `verified` when the answer was checked, `unverified` with `X-Lumen-Reason` when it passed through.

To let the proxy search your own documents and take feedback on its answers, add `--collection NAME` and see [Search your own documents](../proxy.md#search-your-own-documents); `examples/proxy-retrieval/run.sh` runs that with curl, Python and Node.

`examples/proxy-openai/run.sh` runs this with a mock upstream and the unmodified `openai` SDK. Modes, evidence rules and streaming are on [the proxy page](../proxy.md).
