# Technical audit

Audit of commit `6706951` (2026-12-01). It checks the published claims against the committed evidence and reviews the code for what a team deployment needs. Every number below names its source and keeps the label type used in [`docs/claims-ledger.md`](../claims-ledger.md). UNKNOWN marks a value that the committed files cannot settle.

## 1. Scope and method

- Read: the ten crates, `python/lumen_lab`, `configs/`, `benchmarks/results/`, `docs/` (ledger, devlogs, book, ADRs), `deploy/`, `.github/workflows/`, `deny.toml`, `migrations/sqlite/`.
- Evidence counts only when it is a committed file. Re-running benchmarks was out of scope: the evaluation freeze forbids reading the lock split and re-running T9, and no model or benchmark was re-tuned.
- Each finding has an id, a severity (High, Medium, Low, Doc), evidence, files, a reproduction, expected and actual behaviour, a fix and the tests that cover the fix. Section 12 shows the status of each finding.

## 2. Architecture and dependency map

```
lumen-cli ──► lumen-server ──► lumen-store ──► lumen-core
    │              ├──► lumen-ingest ─────────► lumen-core
    │              ├──► lumen-llm ────────────► lumen-core
    │              ├──► lumen-models ─────────► lumen-core
    │              ├──► lumen-verify ─────────► lumen-core
    │              └──► lumen-certify ──► lumen-verify, lumen-stats
    └──► lumen-stats, lumen-certify, lumen-verify, lumen-ingest, lumen-models, lumen-store
python/lumen_lab ──HTTP──► lumen-server (the lab calls the public API)
web/ ──HTTP──► lumen-server (/v1/*)
```

- **Storage.** SQLite in WAL mode (`crates/lumen-store/src/meta.rs`), forward-only migrations `migrations/sqlite/0001`–`0007` applied under `PRAGMA user_version`. tantivy keyword index and a flat vector store per index under `indexes/<id>/`. Qdrant over REST is optional.
- **Access.** `crates/lumen-server/src/api/guard.rs` turns a bearer key into a `Caller` (`crates/lumen-server/src/access.rs`). `Caller::Owner` applies when no key is sent and none is required; the browser guard then only accepts loopback hosts. `Caller::Key(groups)` reads collections that are open or list one of its groups; group `*` sees everything and passes `owner_only`. MCP over stdio runs as the owner.
- **Answer path.** retrieve (dense + keyword, fused, optional rerank) → relevance gate and calibrated abstention → generation (LLM policy per collection: `local_only`, `remote_allowed`, `no_llm`) → per-sentence verification (`lumen-verify`) → trace.

Weak points found while mapping, detailed in the sections below: authorization has one level (read) for every action, there is no record of who changed what, and three ingest paths trust any key holder with the server's file system and network.

## 3. Claim verification

| Claim | Ledger label | Rating | Evidence | Notes |
| --- | --- | --- | --- | --- |
| A. Verifier κ 0.51 / 0.81 | human-labelled (raw) | VERIFIED | `benchmarks/results/m22-verifier-human-raw.md`: nli-deberta-v3-xsmall κ 3-class 0.51 [0.39, 0.62], supported-vs-not 0.81 [0.68, 0.92] | Adjudicated 0.79 / 0.85 rest on 24 labels corrected by an AI assistant, not blind (`m22-verifier-human-adjudicated.md` header). |
| A. Swaps 7/15, negations 15/20 | model-judged (adjudicated labels) | VERIFIED, as labelled | `benchmarks/results/m22-verifier-human-adjudicated.md`, `m22-verifier-swaps.md` | 7/15 is the adjudicated swapped column (0.47); 15/20 the negated column (0.75). On the raw labels the xsmall swapped column is 0.67 (10/15), negated unchanged. The swap figure depends on the adjudication; finding VER-1. |
| B. Coverage 27.9% / 14.6% at 5% risk over all questions | synthetic-retrieval-labelled | PARTIALLY VERIFIED | `benchmarks/results/rust-synth-a3-context-calibration.json` (threshold 0.8441, 140 calibration cases), `rmcp-synth-a3-context-calibration.json` (0.7740, 151 cases), `docs/devlog/M4.md` | 27.9% = 39/140 and 14.6% = 22/151. The devlog risks 4.3% / 4.0% equal 6/140 and 6/151, and its bounds 5.0% / 4.6% equal (6+1)/141 and (6+1)/152, the CRC bound with 6 wrong answers, which is consistent. The chosen point itself is not stored: `thin()` keeps 60 curve points and dropped it, so the bound cannot be read back from the file. Finding STAT-1. |
| C. Recall@2k 0.893 | synthetic-retrieval-labelled | VERIFIED | `benchmarks/results/rust-synth-a3-context.md`, `rust-synth-tuned.md`: default-context/hybrid 0.893 [0.859, 0.925] | |
| C. Recall@2k 0.803 (rmcp) | synthetic-retrieval-labelled | VERIFIED | `benchmarks/results/m15-autolab-rmcp.md` default/hybrid n=199; `rmcp-a6-rerank256.md` code-context/hybrid 0.803 [0.758, 0.846] | Two configurations reach the same value; the ledger names "stage-1 rmcp runs". |
| C. Human set 0.848 | human-labelled questions | VERIFIED, as labelled | `benchmarks/results/rust-real-stage1.md` adapted/hybrid 0.848 [0.755, 0.932]; `docs/devlog/M2.md` +0.094 [+0.026, +0.170], p 0.033 (sign-flip, BH q=0.10) | The author of the gold spans is not recorded (ledger row 3). |
| D. Injection 64–89% → 0% | constructed, mock LLM | VERIFIED, as labelled | `benchmarks/results/m14-attack.md`, `m14-attack-rmcp.md`; `docs/devlog/M14.md` §3 | The mock copies evidence and does not follow instructions, so "success" means poisoned text reached the answer. Real-model compliance is UNKNOWN. False-statement payloads are unchanged by scrubbing (85.7% / 89.5%). Finding INJ-1. |
| E. 2,457 spans, zero false anchors | constructed | VERIFIED, as labelled | `benchmarks/results/m24-real-edit-reanchoring.md` lines 70–72: anchor and both 100.0% [99.8, 100.0] (2457/2457) | Easy strata only (ledger row 8). |
| E. 2,511 audit verdicts | constructed | VERIFIED, as labelled | `benchmarks/results/m25-citation-audit.md` line 23 and `m40-evidence-recheck.md` line 23: 2511/2511 | |
| F. Auth | code | VERIFIED | `guard.rs`: SHA-256-hashed `lmn_` keys, bearer auth, `LUMEN_REQUIRE_AUTH` | |
| F. RBAC | code | NOT PRESENT | `access.rs`: read groups only; every write uses `Engine::readable` | Findings SEC-1 to SEC-3. |
| F. SSO / OIDC, organizations, tenants | code | NOT PRESENT | PLAN v2 lists them as non-goals for v1 | Finding ENT-1, owner decision. |
| F. Audit log | code | NOT PRESENT | no audit table or writer in `crates/` | Finding SEC-4. |
| F. Quotas | code | PARTIAL | token bucket per key or IP (`guard.rs`), body caps, admission control (`admission.rs`); no storage or ingest quota | Finding ENT-1. |
| F. Encryption at rest | code | NOT PRESENT | no encryption in `lumen-store` | Finding ENT-2. |
| F. Backup / restore | docs | PARTIAL | `docs/book/src/operations.md` line 13: stop and copy, or `sqlite3 .backup` | No command, the indexes are not covered by the online path, restore is not tested. Finding ENT-3. |
| G. Observability, reliability | code | VERIFIED | `/health`, `/ready`, `/metrics` with stage histograms (`operations.md`), admission control with `503` and `Retry-After`, LLM circuit breaker (`lumen-llm/src/breaker.rs`), graceful shutdown | The rate limiter grows without bound, finding SEC-5. |
| H. Ingestion safety | code | PARTIALLY VERIFIED | `lumen-ingest/src/net.rs`: resolve-then-pin, private ranges refused, 3 redirects re-checked, 5 MB cap, tests `blocks_private_ranges`, `refuses_loopback_urls` | IPv6 transition ranges pass the filter (SEC-6); git URLs and server paths are not checked (SEC-2). |
| I. Supply chain | CI | PARTIALLY VERIFIED | `ci.yml`: cargo-deny, cargo-audit; `release.yml`: CycloneDX SBOM, build provenance attestation, SHA256SUMS; `deny.toml` license allow-list | 22 of 23 distinct third-party actions are pinned by mutable tags. Finding SUP-1. |

## 4. Security findings

### SEC-1 (High): any key that can read a collection can reconfigure it

- **Evidence.** `routes.rs` `update_collection` (line 94), `put_calibration` (line 1436), `start_ingest` (line 383), `put_projection`, `create_eval_set` (line 913), `put_experiment` (line 1324), `promote` (line 1212) all authorize with `e.readable(&caller, &id)`. `access.rs` has no notion of write or admin rights.
- **Reproduction.** Create a key with group `docs`, open collection `docs` to that group, then with that key `PATCH /v1/collections/docs {"llm_policy":"remote_allowed"}` and `PUT /v1/calibration?collection=docs` with `threshold: 0`.
- **Expected.** A key meant for asking questions cannot move a `local_only` collection to a hosted LLM or lower the abstention threshold.
- **Actual.** Both succeed. The first sends passages off the machine on the next query; the second makes the engine answer where it would have abstained.
- **Fix.** Keys get a role: `reader` (read, query, verify, feedback), `editor` (also ingest, upload, eval sets, experiments, labels, projections, promote), `admin` (also collection policy, default index, calibration, settings writes, keys, server-path and git ingest). Additive migration `0008_roles.sql`: keys with group `*` become `admin`, all others `editor`, so no existing key loses a right it used. The owner and stdio MCP act as `admin`. ADR 0018.
- **Tests.** Server integration tests per role over every mutating route; store migration test.

### SEC-2 (High): any key can read files and clone repositories as the server

- **Evidence.** `IngestSource::parse` (`lumen-ingest/src/load.rs:81`) accepts server paths and git URLs; `ingest` and MCP `index_source` pass them on after a read check. `mcp.rs:434` answers `NotFound` for missing paths, an existence oracle. `docs/book/src/security.md` "Out of scope" states the trust.
- **Reproduction.** With any key: `POST /v1/collections/x/ingest {"source":"/etc"}`, then query `x`.
- **Expected.** Only an administrator chooses what on the server is indexed.
- **Actual.** Any key holder can.
- **Fix.** Server-path and git sources need `admin`; web URLs (SSRF-checked) and uploads need `editor`.
- **Tests.** Editor key refused on path and git sources with `403`, HTTP and MCP; admin accepted.

### SEC-3 (Medium): a scoped key creates collections every key can read

- **Evidence.** `create_collection` (`routes.rs:65`) and MCP `collection_or_create` create collections with empty `read_groups`, which `can_read` treats as open.
- **Expected.** A key restricted to group `hr` creates collections visible to `hr`.
- **Actual.** The new collection is open to every key.
- **Fix.** A collection created by a key that does not see everything gets that key's groups as read groups.
- **Tests.** Create through HTTP and MCP with a scoped key, read with a key of another group: `404`.

### SEC-4 (Medium): no audit log

- **Evidence.** No audit table or writer in `crates/`.
- **Expected.** A record of each state-changing request: who (key id or owner), what (method, route, target), when, outcome.
- **Fix.** Additive table `audit_events`, written by the guard for every non-GET request to a protected route; `GET /v1/audit` (admin) and `lumen audit` read it. Request bodies are not stored.
- **Tests.** Mutating request recorded with key id and status; GET not recorded; reader refused on `/v1/audit`.

### SEC-5 (Low): rate limiter memory grows without bound

- **Evidence.** `RateLimiter` in `guard.rs` inserts a bucket per key or client address and never removes one.
- **Expected.** Memory bounded by the active client set.
- **Fix.** Drop buckets that have refilled to capacity when the map passes a size bound.
- **Tests.** Unit test: after many distinct clients go idle, the map shrinks; active buckets keep their state.

### SEC-6 (Low): IPv6 transition addresses pass the SSRF filter

- **Evidence.** `net.rs` `is_public` maps only `::ffff:a.b.c.d`. NAT64 `64:ff9b::/96`, 6to4 `2002::/16`, Teredo `2001::/32` and IPv4-compatible `::a.b.c.d` can embed private IPv4 addresses.
- **Fix.** Extract the embedded IPv4 address for NAT64, 6to4 and IPv4-compatible forms and apply the IPv4 rules; refuse Teredo.
- **Tests.** Extend `blocks_private_ranges`.

## 5. Statistics findings

### STAT-1 (Doc): the chosen calibration point is not stored

- **Evidence.** `python/lumen_lab/calibrate.py` `payload()` stores `threshold` and `thin(curve)` (60 points); the chosen point's coverage, risk and bound are not in the file.
- **Expected.** The published coverage and bound can be read from the committed artifact.
- **Fix.** `payload()` adds `chosen: {threshold, coverage, risk, risk_upper}`. Existing files are not rewritten (no re-run under the freeze); the ledger notes the reconciliation in section 3.
- **Tests.** `test_calibrate.py`: the payload's `chosen` equals the result's chosen point.

### STAT-2 (Doc): the coverage guarantee is marginal

The CRC bound `(n·R̂ + 1)/(n + 1) ≤ α` holds in expectation over exchangeable calibration and test draws. It is not a per-batch guarantee, and the threshold is chosen on the same 140 / 151 cases whose coverage is reported. The ledger already marks the labels as synthetic. Fix: one sentence in the ledger row and the README limits paragraph.

## 6. Verifier and retrieval findings

### VER-1 (Doc): the swap figure rests on adjudicated labels

7/15 swaps caught (0.47) uses labels of which 24 were corrected by an AI assistant; on the owner's raw labels the same xsmall run scores 10/15 on swaps (0.67) and 15/20 on negations. The published figure is the lower of the two, so it does not overstate, but a reader cannot tell it depends on the adjudication. Fix: ledger row 14 and the README limit name both figures.

## 7. Citation and provenance findings

No defect found. Claims 8 and 11 hold as constructed results on easy strata. The verifier crate has no HTTP client (test `crates/lumen-verify`), and `no_llm` is tested on every entry point.

## 8. Enterprise findings

### ENT-1 (Owner decision): no organizations, tenants, SSO/OIDC or usage quotas

PLAN v2 lists multi-tenant SaaS, user accounts and SSO as non-goals. Adding them changes the data model (every row gains a tenant), the auth model (sessions, an identity provider) and the threat model. This is a major architectural decision and is left to the owner. Roles (SEC-1) and the audit log (SEC-4) are the parts that fit the current single-team model.

### ENT-2 (Owner decision): no encryption at rest

SQLite, tantivy and the vector files are plain files. SQLCipher would add a C dependency and key management; the standard alternative is volume encryption (BitLocker, LUKS, encrypted cloud volumes). Until the owner decides, the operations guide states that data at rest is protected only by the file system and recommends volume encryption.

### ENT-3 (Medium): no backup command and no tested restore

- **Evidence.** `operations.md` line 13 offers `sqlite3 .backup`, which copies the database but not `indexes/`.
- **Fix.** `lumen backup <dir>` writes a consistent database copy with `VACUUM INTO` and copies the index directories; `lumen restore <dir>` refuses to overwrite a non-empty data directory. The guide documents both.
- **Tests.** CLI test: ingest, back up, restore into an empty directory, query returns the same passage.

## 9. Ingestion and reliability findings

### INJ-1 (Blocked): injection results come from a mock generator

The 64–89% → 0% result shows that scrubbing keeps poisoned text out of the answer. Whether a real model obeys unscrubbed instructions is UNKNOWN. Measuring it needs a hosted LLM (paid) or a local LLM (excluded on the build machine). Blocker: owner approval for a paid run.

SEC-2 and SEC-6 above cover the ingest attack surface.

## 10. Supply chain and CI findings

### SUP-1 (Medium): third-party actions pinned by tag

- **Evidence.** `.github/workflows/*.yml` use `@v4`, `@v5`, `@stable`, `@release/v1`; only `anchore/sbom-action` is pinned by commit. `release.yml` runs with `attestations: write` and `id-token: write`.
- **Expected.** A moved tag cannot change code that runs with signing rights.
- **Fix.** Pin every third-party action to a full commit SHA with the tag as a trailing comment.
- **Tests.** A CI step fails when a `uses:` line names a third-party action without a 40-character SHA.

## 11. Licensing (owner decision)

### LIC-1 (High for commercial use): non-commercial model and data

The MS MARCO cross-encoder reranker and the RAGTruth-derived thresholds carry non-commercial terms (ledger rows 23–25, open item O1). A paid tier needs a commercially licensed reranker and thresholds re-fit on permissive data, with the claims that depend on them re-measured. Blocker: owner licensing decision.

## 12. Remediation plan

| Id | Severity | Stage | Plan |
| --- | --- | --- | --- |
| SEC-1 | High | Security | roles, migration 0008, ADR 0018 |
| SEC-2 | High | Security | admin-only path and git ingest |
| SEC-3 | Medium | Security | creator's groups on new collections |
| SEC-4 | Medium | Enterprise | audit table, guard writer, `/v1/audit`, `lumen audit` |
| SEC-5 | Low | Reliability | bounded rate limiter |
| SEC-6 | Low | Ingestion | IPv6 transition ranges |
| STAT-1 | Doc | Statistics | store the chosen point |
| STAT-2 | Doc | Statistics | ledger and README wording |
| VER-1 | Doc | Verifier | ledger note |
| ENT-3 | Medium | Enterprise | `lumen backup` / `lumen restore` |
| SUP-1 | Medium | Supply chain | SHA pinning and a CI check |
| ENT-1 | — | Owner | tenants, SSO, quotas |
| ENT-2 | — | Owner | encryption at rest |
| INJ-1 | — | Owner | paid real-LLM attack run |
| LIC-1 | — | Owner | O1 licensing |

The status of each item after remediation is recorded in [`ENTERPRISE_READINESS.md`](ENTERPRISE_READINESS.md).
