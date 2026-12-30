# Architecture

## How a query runs

```mermaid
flowchart LR
    Q([Question]) --> G{Unmentioned<br/>term?}
    G -- yes --> A1([Not found:<br/>unmentioned_term])
    G -- no --> R[Hybrid retrieval<br/>dense + BM25<br/>fused by RRF]
    R --> P[Pack sources<br/>to a token budget]
    P --> C{Retrieval<br/>strong enough?}
    C -- too weak --> A2([Not found:<br/>weak_retrieval])
    C -- ok --> L[LLM writes the answer<br/>citing its sources]
    L -- tokens stream --> U([Reader])
    L -- each sentence --> V[Verifier]
    V -- verdicts stream --> U
    V --> T[(Trace: spans, scores,<br/>verdicts, timings)]
```

Ingest prepares the index the query pipeline reads:

```mermaid
flowchart LR
    S[Files, git repos,<br/>web pages] --> L[Load and<br/>normalise text]
    L --> SC[Screen hidden text<br/>and injections]
    SC --> CH[Chunk by structure]
    CH --> E[Embed on the CPU]
    CH --> B[BM25 keyword index]
    E --> DB[(Store: documents, revisions,<br/>spans, vectors, keywords)]
    B --> DB
```

Files are normalised to text, chunked, embedded on the CPU and indexed for dense and keyword search. Gold evidence and citations are character spans, so they survive re-chunking and are re-anchored when a document changes. The verifier runs off the token path; the verified answer keeps only supported sentences. Every query stores what was retrieved, packed, generated and checked.

## Crates

```mermaid
flowchart TB
    subgraph clients[Clients]
        WEB[Web app<br/>React + three.js]
        CLI[lumen CLI]
        MCP[MCP clients]
        OAI[OpenAI clients]
        LAB[lumen-lab<br/>Python]
    end
    subgraph bin[lumen binary]
        SRV[lumen-server<br/>axum: REST, SSE, MCP, OpenAI routes,<br/>auth, rate limit, admission control]
        ING[lumen-ingest<br/>PDF, docx, HTML, code, git, web]
        MOD[lumen-models<br/>ONNX: embedder, reranker, NLI]
        LLM[lumen-llm<br/>providers, connections,<br/>circuit breaker, cache]
        STO[lumen-store<br/>SQLite, vectors, BM25,<br/>revisions, traces]
        CORE[lumen-core<br/>spans, text, budgets, temporal]
    end
    PROV[(Ollama / Groq /<br/>Gemini / OpenRouter)]
    QD[(Qdrant, optional)]
    WEB & CLI & MCP & OAI & LAB --> SRV
    CLI --> ING
    SRV --> ING & MOD & LLM & STO
    ING & MOD & LLM & STO --> CORE
    LLM --> PROV
    STO -.-> QD
```

| Crate | Responsibility |
| --- | --- |
| `lumen-core` | Spans in Unicode code points (the same in Rust, Python and the browser), text normalisation, budget tokens, time parsing |
| `lumen-store` | SQLite schema and migrations, brute-force and Qdrant vector backends, BM25, document revisions, traces, keys |
| `lumen-ingest` | Loaders for files, git repositories and web pages; chunkers; hidden-text and injection screening; code-symbol graph |
| `lumen-models` | ONNX Runtime models on the CPU, downloaded and checksummed on first use; hardware profiles |
| `lumen-llm` | Streaming client for OpenAI-style, Anthropic, Gemini and Ollama APIs, provider order, connections that change while Lumen runs, per-collection policy, circuit breaker, generation cache, tool definitions, tool calls and token counts |
| `lumen-server` | Retrieval, answering, verification and abstention; HTTP API with `RFC 7807` errors; MCP; OpenAI routes; web app hosting |
| `lumen-stats` | Clopper-Pearson bounds, reviewer miss bounds from hidden controls, fixed-sequence Learn-then-Test, grounding certificates, confidence sequences and drift alarms; pure Rust |
| `lumen-actions` | Rules that decide whether an action proposed by a model may run, or what to ask the user first; pure logic, called by the tool loop in `lumen-server`, which nothing starts yet |
| `lumen-process` | Starts programs with a cleared environment and stops them with everything they started |
| `lumen-mcp-client` | Connects to MCP servers of others, as a local program or at a web address; reads their tools, notices changes and calls only approved ones; used by the server to add and look at such servers, not by the agent yet |
| `lumen-skills` | Reads folders in the Agent Skills format as instructions, checks that they are the ones the user approved, and gives them no rights; not called yet |
| `lumen-cli` | The `lumen` binary: `serve`, `ingest`, `query`, `ask`, `mcp`, `mock-llm`, keys, collections, indexes, lab tools |

The Python package `lumen-lab` (in `python/`) builds test sets, runs staged experiments with paired bootstrap tests, scores external systems, fits calibration and runs the CI quality gate. Design decisions are recorded in [`docs/adr/`](https://github.com/erdilatifi/lumen/tree/main/docs/adr) and each milestone in [`docs/devlog/`](https://github.com/erdilatifi/lumen/tree/main/docs/devlog).
