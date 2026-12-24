CREATE TABLE spans (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    start INTEGER NOT NULL,
    "end" INTEGER NOT NULL,
    text_hash TEXT NOT NULL,
    prefix_hash TEXT NOT NULL,
    suffix_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (document_id, revision, start, "end")
);
CREATE TRIGGER spans_never_change BEFORE UPDATE ON spans
BEGIN SELECT RAISE(ABORT, 'a span is never changed'); END;

CREATE TABLE claim_evidence (
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    span_id TEXT NOT NULL REFERENCES spans(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    score REAL NOT NULL,
    checker_id TEXT NOT NULL,
    PRIMARY KEY (claim_id, span_id, role)
);
CREATE INDEX claim_evidence_by_span ON claim_evidence (span_id);

CREATE TABLE verdict_state (
    claim_id TEXT PRIMARY KEY REFERENCES claims(id) ON DELETE CASCADE,
    state TEXT NOT NULL,
    reason TEXT NOT NULL,
    checker_id TEXT NOT NULL,
    calibration_id TEXT,
    decided_at INTEGER NOT NULL
);
CREATE INDEX verdict_state_dirty ON verdict_state (decided_at) WHERE state = 'dirty';

CREATE TABLE verdict_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    old_state TEXT,
    new_state TEXT NOT NULL,
    reason TEXT NOT NULL,
    document_id TEXT,
    document_revision INTEGER,
    created_at INTEGER NOT NULL
);
CREATE INDEX verdict_events_by_claim ON verdict_events (claim_id, id);
CREATE TRIGGER verdict_events_never_change BEFORE UPDATE ON verdict_events
BEGIN SELECT RAISE(ABORT, 'a verdict event is never changed'); END;

CREATE TRIGGER removed_documents_need_checks AFTER UPDATE OF removed_at ON documents
WHEN OLD.removed_at IS NULL AND NEW.removed_at IS NOT NULL
BEGIN
    INSERT INTO verdict_events (claim_id, old_state, new_state, reason, document_id, document_revision, created_at)
    SELECT claim_id, state, 'dirty', 'document_removed', NEW.id, NEW.revision, NEW.removed_at FROM verdict_state
    WHERE state IN ('live', 'dirty') AND claim_id IN (SELECT e.claim_id FROM spans s
        JOIN claim_evidence e ON e.span_id = s.id WHERE s.document_id = NEW.id);
    UPDATE verdict_state SET state = 'dirty', reason = 'document_removed', decided_at = NEW.removed_at
    WHERE state = 'live' AND claim_id IN (SELECT e.claim_id FROM spans s
        JOIN claim_evidence e ON e.span_id = s.id WHERE s.document_id = NEW.id);
END;
