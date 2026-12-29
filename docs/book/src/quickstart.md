# Quickstart

## Check an answer from Python

```
pip install lumen-verify
python -m lumen_verify pull nli-deberta-v3-xsmall
```

The second command downloads the verifier model once. Save this as `check.py` and run it:

```python
from lumen_verify import check

passages = ["The server keeps traces for 30 days. Backups run every night."]
answer = "Traces are kept for 30 days. Traces are encrypted with AES-256."
for s in check(answer, passages)["sentences"]:
    print(f"{s['verdict']:<12}{s['text']}")
```

```text
supported   Traces are kept for 30 days.
unsupported Traces are encrypted with AES-256.
```

The second sentence is rejected because the passage says nothing about encryption. Other platforms, timeouts and errors are in [Quickstart: Python](quickstart/python.md); the command line, proxy and GitHub Action have their own pages beside it.

## Score your own retrieval (five minutes, no server)

You need Python 3.13 and [uv](https://docs.astral.sh/uv/). No model or API key is needed.

```
git clone https://github.com/erdilatifi/lumen
cd lumen/python
uv sync
uv run lumen-lab score-external ../examples/score-external/results-paragraphs.jsonl \
  --bundle ../examples/score-external/eval-set.json --budget 60 \
  --baseline ../examples/score-external/results-fixed-120.jsonl
```

The report shows recall at the token budget, context precision, MRR and nDCG@10 with 95% intervals, a paired comparison with the baseline, and the questions whose evidence was lost or gained. [Scoring retrieval](evaluation.md) describes the results format and how to build an eval set on your own documents.

## Run Lumen on your documents

### From a release archive

Download the archive for your platform from the repository's Releases page, check it (see [Verifying a release](security.md#verifying-a-release)), unpack it and run:

```
./lumen serve
```

Open <http://127.0.0.1:7700>. The archive holds the binary, the web app, `configs/` and `.env.example`; no Rust, Node or Python is needed. Windows needs version 10 2004 or later, whose own `DirectML.dll` the binary loads, and the Microsoft Visual C++ Redistributable.

### From source

Rust 1.92 or later, and Node 20 or later with pnpm for the web app:

```
cargo build --release -p lumen-cli
pnpm --dir web install && pnpm --dir web build
./target/release/lumen serve
```

### First run

- Models download on first use into `~/.cache/lumen/models` (`LUMEN_MODELS_DIR` overrides it): the embedder (55 MB with its tokenizer) at the first ingest, then the NLI verifier (96 MB) and the `granite-reranker-english-r2` cross-encoder (154 MB) at the first answer. The default pipeline uses the cross-encoder to judge whether each answer sentence is relevant to the question (`verify.relevance_min`), so it is downloaded even with reranking off; `--rerank` uses the same model. After that Lumen works offline.
- Plan for about 1 GB of free RAM while ingesting and answering.
- Data lives in `./.lumen`; `--data-dir` or `LUMEN_DATA_DIR` changes it. `lumen serve` prints the data, config and model directories it uses.

### Ingest and ask

In the web app: **Knowledge** → create a collection → type the path of a folder and look at what Lumen would read → **Start reading**. You can ask as soon as the first files are read. Single files can be dropped on the same screen. For a git URL or web pages, switch on Developer tools in Settings and use **Documents** → **Add files**. **Ask** a question, click a citation to open the source passage, and open **Details** to see how the answer was found.

From a terminal:

```
lumen ingest ./docs --collection docs
lumen query "how are deploys scheduled" --collection docs
lumen ask "how are deploys scheduled" --collection docs
```

`query` returns ranked passages only; `ask` writes an answer, or prints `abstain (<reason>)` with one of the reasons listed in [the API](api.md#asking-a-question). `ask` needs a model: copy `.env.example` to `.env` and add a Groq, Gemini or OpenRouter key, or run Ollama. With none connected it fails with `no model connected`. To try it offline, `lumen --no-llm ask` answers with sentences copied from your sources, and `lumen ask --provider mock` uses the stand-in started by `lumen mock-llm --port 7701`. See [Configuration](configuration.md).

Once an API key exists, the web app asks for one at the top of every screen and keeps it in that browser only; **Settings** → API keys replaces it. A browser that has no key cannot create one: make the first with `lumen key create <name>` on the computer the server runs on.
