# LangChain

LangChain's `ChatOpenAI` talks to the [verifying proxy](proxy.md) like any OpenAI-compatible server. `examples/langchain/run.sh` runs the code on this page as written against a hosted model, Groq's `openai/gpt-oss-120b` by default, and fails unless the reply comes back `verified`. The `langchain` workflow runs it weekly once the repository has a `GROQ_API_KEY` secret; the last recorded run is in `benchmarks/results/langchain-hosted-2026-12-07.md`.

```python
import subprocess

from langchain_openai import ChatOpenAI

token = subprocess.run(["lumen", "proxy", "token"], capture_output=True, text=True, check=True).stdout.strip()
llm = ChatOpenAI(
    model="gpt-4o-mini",
    base_url="http://127.0.0.1:7702/v1",
    api_key=token,
    include_response_headers=True,
)

reply = llm.invoke([
    ("system", "The cache is flushed when the server stops."),
    ("human", "When is the cache flushed?"),
])
print(reply.response_metadata["headers"]["x-lumen-status"], reply.content)
```

Start the proxy first with `lumen proxy --upstream https://api.openai.com/v1` and the upstream key in `LUMEN_UPSTREAM_API_KEY`. `x-lumen-status` is `verified` when at least one sentence is supported, and the reply then holds only supported sentences; the other values are on the [proxy page](proxy.md). Any OpenAI-compatible upstream works the same way. For Groq, use `--upstream https://api.groq.com/openai/v1 --model openai/gpt-oss-120b` with a Groq key in `LUMEN_UPSTREAM_API_KEY`; `--model` sends every request to that model, whatever the client names. Passages reach the proxy as system messages or tool results, so a retriever's documents must be put in the prompt that way; the evidence rules are on the [proxy page](proxy.md).

To check an answer you already have against its retrieved documents, use the `GroundingCheck` runnable on the [Integrations](integrations.md#langchain) page.
