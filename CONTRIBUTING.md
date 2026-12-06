# Contributing

Issues and pull requests are welcome. For a change larger than a bug fix, open an issue first so the design can be agreed before the work.

## Layout

| Path | Language | What |
| --- | --- | --- |
| `crates/` | Rust | `lumen-core`, `lumen-store`, `lumen-ingest`, `lumen-models`, `lumen-llm`, `lumen-server`, `lumen-cli` |
| `python/` | Python 3.13, uv | `lumen_lab`: test sets, metrics, experiments, calibration |
| `web/` | TypeScript, React, pnpm | web app and the Observatory |
| `configs/` | YAML, Markdown | pipelines, prompts, providers |
| `docs/adr/` | Markdown | design decisions; add one for a decision that is hard to reverse |

## Build and test

Rust 1.92+:

```
cargo build -p lumen-cli
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

Python, from `python/`:

```
uv sync
uv run pytest
uv run ruff check . && uv run ruff format --check . && uv run mypy lumen_lab
```

Web, from `web/`:

```
pnpm install
pnpm dev
pnpm test
pnpm lint
pnpm build
```

`pnpm dev` proxies the API to `http://127.0.0.1:7700`. Set `LUMEN_API` to point it at a server on another address, such as a second `lumen serve --port 7710` with its own `--data-dir`.

Dependency checks use `deny.toml` at the repository root: advisories (with each ignored advisory named and explained), licences, bans and sources. CI runs it on every push through `cargo-deny-action`. To run it locally:

```
cargo install --locked cargo-deny cargo-audit
cargo deny check
cargo audit
```

Untrusted input (upload bodies, ingested files, offsets in API calls) is covered by property tests in `crates/lumen-ingest/src/untrusted.rs` and `crates/lumen-core/tests/untrusted_reanchor.rs`. They write no regression files; a failure prints the shrunk input that triggers it, which belongs in a plain unit test next to the fix.

If you change the HTTP API, regenerate the contract and commit it: `cargo run -q -p lumen-cli -- openapi > web/src/api/openapi.json`. CI fails when it is out of date.

Run Lumen locally with `cargo run -p lumen-cli -- serve` and, for answers without an API key, `cargo run -p lumen-cli -- mock-llm --port 7701`. Ingest and query from the CLI with `cargo run -p lumen-cli -- ingest <path> --collection docs` and `cargo run -p lumen-cli -- query "..." --collection docs`.

The workspace is tuned for a 6 GB laptop: Cargo runs at most 4 jobs (`.cargo/config.toml`) and debug info is line tables only. Large builds go faster with other memory-hungry programs closed.

## Code style

- No comments in code. Names, types and small functions carry the meaning.
- Keep changes small and readable. No dead code and no abstractions for cases that do not exist yet.
- Follow each language's tools: `rustfmt` and `clippy` for Rust, `ruff` and strict `mypy` for Python, `eslint` and strict TypeScript for the web app.
- Prefer the standard library and existing dependencies. A new dependency needs a reason in the pull request.
- Errors are values: `thiserror` in libraries, `anyhow` only in binaries, RFC 7807 problem details at the HTTP boundary.
- Metrics changes need a test that shows the behaviour, and any published number they affect needs a note in `docs/devlog/`.

## Commits and pull requests

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `docs:`, `test:`, `chore:`, `refactor:`, with an optional scope such as `feat(lab):`. Release notes and versions are generated from them by release-please.

Before opening a pull request, run the build, test and lint commands for every part you touched. Pull requests that change retrieval, configs or the lab also run the evaluation gate (`.github/workflows/eval-gate.yml`), which fails when recall on the smoke set drops.

By contributing you agree that your contribution is licensed under Apache-2.0, the licence of this repository.
