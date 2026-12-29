# Contributing

Issues and pull requests are welcome. For a change larger than a bug fix, open an issue first so the design can be agreed before the work.

## Layout

| Path | Language | What |
| --- | --- | --- |
| `crates/` | Rust | `lumen-core`, `lumen-store`, `lumen-ingest`, `lumen-models`, `lumen-llm`, `lumen-verify`, `lumen-stats`, `lumen-certify`, `lumen-actions`, `lumen-skills`, `lumen-process`, `lumen-mcp-client`, `lumen-server`, `lumen-cli` |
| `sdk/python/` | Python 3.9+ | `lumen-verify`, the Python package on PyPI |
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

Run Lumen locally with `cargo run -p lumen-cli -- serve` and, for answers without an API key, `cargo run -p lumen-cli -- mock-llm --port 7701` with `LUMEN_LLM_PROVIDER=mock` set for the server. Ingest and query from the CLI with `cargo run -p lumen-cli -- ingest <path> --collection docs` and `cargo run -p lumen-cli -- query "..." --collection docs`.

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

## Sign-off

Every commit in a pull request must carry a sign-off line that certifies the Developer Certificate of Origin 1.1 below. There is no contributor licence agreement; contributions are licensed under [Apache-2.0](LICENSE), the licence of this repository.

Add the line with `git commit -s`:

```
Signed-off-by: Your Name <you@example.com>
```

The name and email must match the commit author. To add a missing sign-off to the last commit, run `git commit --amend -s`; for several commits, `git rebase --signoff main`. The `dco` workflow checks every non-merge, non-bot commit of a pull request and fails when one lacks a sign-off matching its author. A pull request whose commits lack a sign-off is not merged.

```
Developer Certificate of Origin
Version 1.1

Copyright (C) 2004, 2006 The Linux Foundation and its contributors.

Everyone is permitted to copy and distribute verbatim copies of this
license document, but changing it is not allowed.


Developer's Certificate of Origin 1.1

By making a contribution to this project, I certify that:

(a) The contribution was created in whole or in part by me and I
    have the right to submit it under the open source license
    indicated in the file; or

(b) The contribution is based upon previous work that, to the best
    of my knowledge, is covered under an appropriate open source
    license and I have the right under that license to submit that
    work with modifications, whether created in whole or in part
    by me, under the same open source license (unless I am
    permitted to submit under a different license), as indicated
    in the file; or

(c) The contribution was provided directly to me by some other
    person who certified (a), (b) or (c) and I have not modified
    it.

(d) I understand and agree that this project and the contribution
    are public and that a record of the contribution (including all
    personal information I submit with it, including my sign-off) is
    maintained indefinitely and may be redistributed consistent with
    this project or the open source license(s) involved.
```
