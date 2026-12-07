# LangChain page against a hosted model

- Date: 2026-12-07
- Page: `docs/book/src/langchain.md`, run as written by `examples/langchain/run_page.py` (it executes the page's one Python block and checks the reply)
- Client: `langchain-openai==1.8.7` (`examples/langchain/requirements.txt`), Python 3.13
- Proxy: `lumen 0.1.2` release build of 2026-12-06 22:50, after the last proxy change (`332a402`, 2026-11-30); lexical verifier (`examples/lib/lexical.sh`), `--mode filter`
- Upstream: Groq, `https://api.groq.com/openai/v1`, pinned with `--model openai/gpt-oss-120b`
- Machine: the project laptop (Windows 11, Git Bash). No local model ran; the generator is hosted.

## Command

```bash
LUMEN_UPSTREAM_API_KEY=<a Groq key> LUMEN_BIN=target/release/lumen examples/langchain/run.sh
```

## Output

```
verified The cache is flushed when the server stops.
langchain page: x-lumen-status=verified model=openai/gpt-oss-120b
lumen proxy (filter) on http://127.0.0.1:7702/v1 -> https://api.groq.com
proxy request route="/v1/chat/completions" http=200 lumen="verified" reason="-" ms=836 upstream=https://api.groq.com
```

The first line is the page's own `print`. The script fails unless `x-lumen-status` is `verified` and the reply is not the proxy's refusal.

## CI

`.github/workflows/langchain.yml` runs the same script weekly and on demand with the repository secret `GROQ_API_KEY`. That secret does not exist yet; adding it is an owner action, and until then the workflow fails at its first step and names the secret.

The first plan was GitHub Models through the runner's `GITHUB_TOKEN`. That service was retired on 2026-07-30: `models.github.ai/inference/chat/completions` now answers every request, with any token, `200 text/plain` `OK` (CI run 47813527326, where the proxy reported "the upstream reply is not JSON").
