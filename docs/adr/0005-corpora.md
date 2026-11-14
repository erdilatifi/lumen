# 0005. Corpora and pins

Status: accepted (M0)

## Decision

Pins live in `benchmarks/corpora.yaml`; `python -m lumen_lab corpora fetch` checks them out into `data/corpora/` (ignored by git).

- **A (prose):** Rust Book @ 2771df16 and Rust Reference @ bcd62f35, one document per Markdown page.
- **B (code and docs):** `modelcontextprotocol/rust-sdk` @ c644b75a, release rmcp-v3.10.0 published 2026-11-12. Criteria from the plan: permissively licensed (Apache-2.0 code, MIT for older contributions, CC-BY-4.0 docs), a release newer than any hosted generator's training data, and a mix of Markdown docs and Rust source to exercise the code chunker. It is also small (about 4 MB), which keeps indexing fast on this laptop.
- **C (dogfooding):** the Lumen repository itself. `local_only`, never sent to a hosted provider, never published.

Candidates considered for B: `tokio-rs/axum` (rejected: years of releases are in every model's training data) and `astral-sh/uv` (rejected: too large to index and evaluate on this machine).
