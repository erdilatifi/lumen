# LangChain

LangChain's `ChatOpenAI` talks to the [verifying proxy](proxy.md) like any OpenAI-compatible server. The `langchain` workflow runs the code on this page as written against a hosted model, `openai/gpt-4o-mini` on GitHub Models, and fails unless the reply comes back `verified` (`examples/langchain/run.sh`).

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

Start the proxy first with `lumen proxy --upstream https://api.openai.com/v1` and the upstream key in `LUMEN_UPSTREAM_API_KEY`. `x-lumen-status` is `verified` when at least one sentence is supported, and the reply then holds only supported sentences; the other values are on the [proxy page](proxy.md). Any OpenAI-compatible upstream works the same way. For GitHub Models, use `--upstream https://models.github.ai/inference --model openai/gpt-4o-mini` with a GitHub token that has the `models` permission as the upstream key. Passages reach the proxy as system messages or tool results, so a retriever's documents must be put in the prompt that way; the evidence rules are on the [proxy page](proxy.md).
