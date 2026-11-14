# 0001. Lite profile first: SQLite, exact vector search, embedded tantivy

Status: accepted (M0)

## Context

The build machine has 5.8 GB of RAM, no GPU and Docker that may not run. The plan asks for a single binary that starts with one command and a heavier stack profile for teams.

## Decision

The default profile runs entirely in-process: SQLite in WAL mode for metadata, an exact int8 scan with float rescoring for vectors, and tantivy for BM25. Qdrant is a second implementation of the same `VectorIndex` trait, selected with `LUMEN_VECTOR_BACKEND=qdrant`. Postgres is a stretch item and is dropped first.

## Consequences

- `lumen serve` needs no services. CI and the replay demo use the same code path as users.
- Exact search has perfect recall; its cost is linear. The benchmark in `benchmarks/` shows where HNSW overtakes it.
- Both vector backends must pass `lumen-store`'s conformance suite.
