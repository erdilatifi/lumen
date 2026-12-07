# LangChain

LangChain's `ChatOpenAI` talks to the [verifying proxy](proxy.md) like any OpenAI-compatible server. This page is not run in CI.

```python
import subprocess

from langchain_openai import ChatOpenAI

token = subprocess.run(["lumen", "proxy", "token"], capture_output=True, text=True, check=True).stdout.strip()
llm = ChatOpenAI(model="gpt-4o-mini", base_url="http://127.0.0.1:7702/v1", api_key=token)

reply = llm.invoke([
    ("system", "The cache is flushed when the server stops."),
    ("human", "When is the cache flushed?"),
])
print(reply.content)
```

Start the proxy first with `lumen proxy --upstream https://api.openai.com/v1` and the upstream key in `LUMEN_UPSTREAM_API_KEY`. Passages reach the proxy as system messages or tool results, so a retriever's documents must be put in the prompt that way; the evidence rules are on the [proxy page](proxy.md).

To check an answer you already have against its retrieved documents, use the `GroundingCheck` runnable on the [Integrations](integrations.md#langchain) page.
