# 0014. Documents have revisions; spans name the revision they point into

Status: proposed (draft, not built)

## Context

A span is `(document_id, start, end)` in code points (ADR 0003). When a document is re-ingested with new content, `upsert_document` overwrites its text and `content_hash` in place. Several things then point at text that no longer exists:

- gold spans in eval sets, until someone runs `POST /v1/eval-sets/{id}/reanchor`;
- citations and evidence offsets stored in traces, which then highlight the wrong passage;
- chunk offsets in indexes built before the change;
- exported eval bundles and external results scored against them, with no way to tell that the text differs.

Re-anchoring (`lumen_core::span::reanchor`) can move a span to new text, but nothing records which text a span was measured against, so there is no way to know when re-anchoring is needed or to show an old citation faithfully.

## Decision

1. **A revision per content change.** New table `document_revisions (document_id, revision, content_hash, text, char_len, created_at)`, primary key `(document_id, revision)`. `documents` gains `revision`, the current one. `upsert_document` inserts a revision only when the content hash changes; re-ingesting identical text stays a no-op.
2. **Spans carry the revision.** `Span` gains `revision: Option<u32>`, `#[serde(default)]`, so existing JSON, eval cases and API clients keep working; `None` means "current at the time it was written" and is filled in by the migration. `Anchor` gains `document_hash`.
3. **Reads are revision-aware.** `GET /v1/documents/{id}/source?revision=n` serves old text, so a trace's citations highlight what the answer actually saw. Traces, sources and claim checks record the revision they used.
4. **Scoring refuses silent drift.** `lumen-lab stage1`, `gate` and `score-external` compare each gold span's revision with the current one. Spans on an old revision are re-anchored first (exact, fuzzy or stale, as today) and the report states the counts; stale spans are excluded and counted, never scored as misses. Eval bundles store `revision` and `content_hash` per document, and `score-external` warns when a passage names a document whose hash differs.
5. **Indexes record what they were built from.** An index stores the revision of each document it chunked; `GET /v1/collections/{id}/indexes` reports an index as `outdated` when any document has moved on.
6. **Retention.** Revisions referenced by an eval case or a trace are kept; others are pruned after 30 days by `lumen gc`. Text is small next to vectors, so no diffing or compression in the first version.

Migration `0002_revisions.sql` adds the table and columns, copies every current document into revision 1 and sets `revision = 1` on existing spans and anchors.

## Alternatives

- **Content hash instead of a revision number.** Hashes are stable across machines and need no counter, but give no order and are awkward in URLs. The design stores both: the number for order, the hash for identity in bundles.
- **Re-anchor on every ingest.** Keeps the current model, but rewrites gold data silently and still cannot show old citations.
- **Git-style diffs between revisions.** Saves space; not worth the complexity at the sizes Lumen targets (ADR 0001).

## Consequences

- One more join on document reads; the current revision stays in `documents`, so the hot path is unchanged.
- The OpenAPI contract changes in a backward-compatible way: new optional fields and one query parameter.
- Re-anchoring becomes an explicit, reported step in every evaluation instead of a manual one.
- Out of scope: per-revision indexes, branching, and revisions of configs or prompts (prompts are already versioned).
