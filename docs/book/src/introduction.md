# Lumen

Lumen stores the evidence for a question as character spans in the source documents, not as chunk ids. One set of gold spans can therefore score any retrieval pipeline: a different chunker, embedder or reranker, or a system Lumen did not build. When a document changes, the spans are re-anchored to the new text and every scoring run reports how many moved.

Lumen is also a self-hosted question-answering engine: one Rust binary with SQLite and small CPU models, plus any OpenAI-compatible LLM. It links each answer sentence to the passage it came from, checks the sentence against that passage with a local NLI model, and abstains when the evidence is weak.

## Who it is for

- Teams that change their RAG pipeline and want to know, question by question, which evidence a change lost or gained.
- Developers who want answers over their own documents and code that they can check against the source, from a browser, a terminal, an MCP client or any OpenAI client.

## What runs where

| Part | Language | Role |
| --- | --- | --- |
| `lumen` binary | Rust | ingest, index, retrieve, answer, verify; HTTP API, MCP server and the web app |
| `lumen-lab` | Python | test sets, staged experiments, external scoring, quality gate, calibration |
| Web app | TypeScript, React | Ask, Trace, the Observatory (a 3D map of the index and query replay), Lab, Knowledge, Documents and Certify. The Observatory, Lab, Certify, Review, Share and Documents screens join the menu once Developer tools is switched on in Settings |

Everything runs on a 6 GB laptop without a GPU. Nothing leaves the machine unless a collection is set to `remote_allowed` and a hosted LLM is configured.

## Where the numbers are

Every number in these pages comes from a committed file under `benchmarks/` or `docs/` in the repository, labelled with the data it was measured on. `docs/claims-ledger.md` names the file and label type behind each headline number, and `docs/claims-audit.md` records how every claim was checked. Read [Limits](limits.md) before relying on any of them.
