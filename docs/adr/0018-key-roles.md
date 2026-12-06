# 0018. Reader, editor and admin roles on API keys

Status: accepted (built 2026-12-01)

## Context

Access groups (`docs/RUNBOOK.md`, "Access groups") decide which collections a key can read. Before this change every key that could read a collection could also change it: create collections, upload and ingest, change the LLM policy, write eval sets and labels, and promote experiments. The technical audit (`docs/audit/TECHNICAL_AUDIT.md`, ENT findings) listed the missing separation between reading and writing as a blocker for shared deployments, where a chat bot needs search and ask but must not ingest or reconfigure anything.

## Decision

1. Each key carries one role, ordered `reader < editor < admin`. The role is stored in a new `role` column on `api_keys` (migration `0008_roles.sql`).
2. **Reader** reads: list, search, ask, traces, jobs, eval results, the Observatory routes.
3. **Editor** also writes inside collections it can read: create collections, upload and URL ingest, eval sets and cases, re-anchoring, experiments and promotion, projections and embeddings, and certification labels.
4. **Admin** also changes server-side state: collection settings (`PATCH /v1/collections/{name}`), per-collection calibration, and ingest from a server path or a git repository, over HTTP and the MCP `index_source` tool. The key routes and the global calibration need an admin key in group `*`.
5. The owner (no keys configured, the CLI, MCP over stdio) acts as admin and sees everything.
6. A collection created by a key whose groups do not include `*` gets that key's groups as its read groups, so a scoped editor cannot create a collection that every key reads.
7. Role checks run after the readable check, so a hidden collection still answers `404` rather than revealing itself with `403`. A role that is too low answers RFC 7807 `403` with the role needed and the role held.
8. **Migration.** Existing keys in group `*` become admin and all others editor, so nothing they could do before is lost. New keys default to admin when their groups include `*` and editor otherwise; `lumen key create --role` and `"role"` in `POST /v1/keys` set it, `lumen key role <id> <role>` changes it.

## Alternatives

- **Per-collection grants** (a role per key and collection). More precise, but needs a grant table, a UI and a migration of every collection; one role per key covers the bot versus operator split the audit asked for.
- **Write groups next to read groups.** Doubles the group configuration on every collection and still leaves server-level actions (path ingest, key management) without a rule.
- **Reader as the migration default.** Safer for new keys, but would silently break every existing integration that ingests.

## Consequences

- A reader key can be handed to a chat bot or an MCP client without it being able to ingest, reconfigure or relabel.
- Path and git ingest read the server's file system, so only admins may start them.
- Roles do not give tenancy, quotas or SSO; those remain open (`docs/audit/ENTERPRISE_READINESS.md`).

## As built

- `crates/lumen-store/src/records.rs` (`Role`), `crates/lumen-store/src/meta.rs` (migration 8, `set_key_role`).
- `crates/lumen-server/src/access.rs` (`Caller::require`, `require_everything`, `writable`, `administrable`, `create_owned`).
- Tests: `key_roles_decide_who_can_change_what` in `crates/lumen-server/tests/api.rs`, and unit tests in `access.rs` and `meta.rs`.
