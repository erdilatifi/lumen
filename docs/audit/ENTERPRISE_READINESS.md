# Enterprise readiness

Date: 2026-12-01. Companion to `docs/audit/TECHNICAL_AUDIT.md`, which holds the evidence for every finding named here.

## Verdict

Lumen is ready for a single team that runs it on its own hardware and trusts its administrators. It is not enterprise-ready: it has no tenants, no single sign-on, no quotas and no encryption at rest, and it takes no legal position on whether the corpora its encoders were pretrained on carry terms (project policy, ADR 0019); its default models' licences and supervised training data allow commercial use (ADR 0019). "Still open" lists how each was decided.

## Before and after

| Area | Before the audit | After remediation | Evidence |
| --- | --- | --- | --- |
| Authorization | Any key that could read a collection could also reconfigure it, relabel it and ingest into it (SEC-1). | Keys carry a role: `reader`, `editor` or `admin` (ADR 0018). Too low a role answers `403`. | `key_roles_decide_who_can_change_what` in `crates/lumen-server/tests/api.rs` |
| Server file access | Any key could ingest a server path or clone a git repository as the server (SEC-2). | Path and git ingest need an admin key, over HTTP and MCP. | same test; `access.rs` unit tests |
| Collection visibility | A scoped key created collections every key could read (SEC-3). | New collections take the creating key's groups unless it holds `*`. | same test |
| Audit trail | None (SEC-4). | Every non-read request that passes the guard is recorded with actor, method, path and status; `GET /v1/audit` (admin in `*`) and `lumen audit` list it. | `changes_through_the_api_are_audited` |
| Rate limiter | Bucket map grew with every distinct key and address (SEC-5). | Map capped at 4,096 buckets; idle buckets are dropped first. | `idle_buckets_are_dropped_and_busy_ones_kept` |
| SSRF filter | IPv6 transition addresses (NAT64, 6to4, Teredo, IPv4-compatible) passed (SEC-6). | The embedded IPv4 address is checked; Teredo and local-use NAT64 are refused. | `net.rs` unit tests |
| Backup and restore | `sqlite3 .backup` copied the database but not the indexes; no restore was tested (ENT-3). | `lumen backup <dir>` writes a consistent database copy (`VACUUM INTO`) plus the index files; `lumen restore <dir>` refuses a data directory that already holds a database. | `a_restored_backup_answers_like_the_original` in `crates/lumen-cli/tests/backup_cli.rs` |
| CI supply chain | Third-party actions pinned by moving tags while the release job holds signing rights (SUP-1). | Every third-party action, in the workflows and in the root `action.yml`, is pinned to a full commit SHA; a CI step fails on any tag or branch reference. | `ci.yml`, step "Actions are pinned to commits" |
| Calibration record | The chosen operating point was not stored (STAT-1). | New calibration files store it. Existing result files are left as written under the evaluation freeze. | commit `04b5e46` |
| Claim wording | Coverage bound and swap count stated without their caveats (STAT-2, VER-1). | The ledger and README state that the bound is marginal and give the raw-label swap count beside the adjudicated one. | `docs/claims-ledger.md` rows 13 and 14, corrections log |

The audit proposed a trailing tag comment next to each pinned SHA. The workflows carry no comments, following the repository's no-comment rule and the one action that was already pinned; `docs/book/src/security.md` gives the command that resolves a tag to its SHA.

## What the audit log does not cover

- Requests refused by the guard itself (`401`, browser-origin refusals, `429`) are not recorded; they never reach a handler.
- MCP calls over HTTP are recorded with the tool names (`/mcp#index_source`, since M53), without their arguments.
- Reads are not recorded.
- The log lives in the same SQLite file as the data, so a person with write access to the data directory can edit it.

## Still open

| Item | What is missing | Blocker |
| --- | --- | --- |
| ENT-1 | Organizations and tenants, SSO or OIDC, per-key quotas | Owner decision: M48 keeps them non-goals; reopening them needs a new plan, since they change the data, auth and threat models. |
| ENT-2 | Encryption at rest | Nothing to build: resolved in M48 by decision, volume encryption as the security guide describes. SQLCipher is not adopted, since it adds a C dependency and key management. |
| INJ-1 | Whether a real LLM obeys unscrubbed injected instructions | Owner approval for a paid hosted-LLM run; a local LLM is excluded on the build machine. |
| LIC-1 | A commercially usable default reranker and thresholds | Fixed in M49: the default and `commercial` pipelines load IBM's granite embedder and cross-encoder, trained without MS MARCO, with no significant loss on any dev set and 57 to 108 ms more engine time (`docs/adr/0019-commercial-default-models.md`); the relevance threshold was fitted on Lumen's own dev sets and the cascade band reproduces on the swap set. Pretraining corpora: settled by owner policy, M56 (ADR 0019). |

## Checks run on 2026-12-01

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | clean |
| `cargo test --workspace` | 645 passed, 0 failed |
| `uv run pytest` | 1,040 passed |
| `ruff check`, `ruff format --check`, `mypy lumen_lab` | clean |
| `pnpm lint`, `pnpm test`, `pnpm build` | clean; 25 files, 111 tests passed |
| `cargo deny` / `cargo audit` | not run locally (tools not installed); the `cargo-deny` CI job covers them |
| Benchmarks against baselines | not rerun: no commit in this remediation touches retrieval, reranking or verification code; the one calibration change (`04b5e46`) stores the chosen point in new files and changes no threshold, and the evaluation freeze forbids retuning |

The audit write adds one SQLite insert to each non-read request; reads are unchanged. Measured in M53 on a GitHub runner: a whole audited `POST /mcp` ping took 0.34 ms p50 and 0.37 ms p95, an upper bound on the write (`benchmarks/verify-load/results.md`).

## What a buyer can check

1. `cargo test --workspace` runs every test named above.
2. `lumen key create bot --groups docs --role reader` makes a key that can search and ask but not change anything.
3. `lumen audit` lists who changed what.
4. `lumen backup` and `lumen restore` move a deployment between machines.
5. Each release ships checksums, an SBOM and a signed provenance attestation (`docs/book/src/security.md`, "Verifying a release").
