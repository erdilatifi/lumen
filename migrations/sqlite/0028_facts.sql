CREATE TABLE facts (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT REFERENCES projects(id),
    kind TEXT NOT NULL,
    statement TEXT NOT NULL,
    level INTEGER NOT NULL CHECK (level BETWEEN 0 AND 3),
    origin TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    replaced_by TEXT REFERENCES facts(id),
    valid_from INTEGER,
    expires_at INTEGER,
    confirmed_at INTEGER,
    verified_at INTEGER,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((level >= 2) = (confirmed_at IS NOT NULL)),
    CHECK ((level = 3) = (verified_at IS NOT NULL)),
    CHECK ((status = 'replaced') = (replaced_by IS NOT NULL))
);
CREATE INDEX facts_by_project ON facts (workspace_id, project_id, updated_at);
CREATE INDEX facts_by_replacement ON facts (replaced_by) WHERE replaced_by IS NOT NULL;

CREATE TABLE fact_sources (
    fact_id TEXT NOT NULL REFERENCES facts(id),
    message_id TEXT REFERENCES messages(id) ON DELETE CASCADE,
    span_id TEXT REFERENCES spans(id) ON DELETE CASCADE,
    supports INTEGER NOT NULL DEFAULT 0,
    CHECK ((message_id IS NULL) <> (span_id IS NULL)),
    CHECK (supports = 0 OR span_id IS NOT NULL),
    UNIQUE (fact_id, message_id),
    UNIQUE (fact_id, span_id)
);
CREATE INDEX fact_sources_by_message ON fact_sources (message_id) WHERE message_id IS NOT NULL;
CREATE INDEX fact_sources_by_span ON fact_sources (span_id) WHERE span_id IS NOT NULL;

CREATE TABLE fact_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    fact_id TEXT NOT NULL REFERENCES facts(id),
    old_level INTEGER,
    new_level INTEGER NOT NULL,
    reason TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX fact_events_by_fact ON fact_events (fact_id, id);
CREATE TRIGGER fact_events_never_change BEFORE UPDATE ON fact_events
BEGIN SELECT RAISE(ABORT, 'a fact event is never changed'); END;

CREATE TRIGGER removed_documents_support_no_fact AFTER UPDATE OF removed_at ON documents
WHEN OLD.removed_at IS NULL AND NEW.removed_at IS NOT NULL
BEGIN
    INSERT INTO fact_events (fact_id, old_level, new_level, reason, created_by, created_at)
    SELECT f.id, f.level, 2, 'document_removed', 'lumen', NEW.removed_at FROM facts f
    WHERE f.level = 3 AND f.id IN (SELECT l.fact_id FROM fact_sources l JOIN spans s ON s.id = l.span_id
        WHERE l.supports = 1 AND s.document_id = NEW.id);
    UPDATE facts SET level = 2, verified_at = NULL, updated_at = NEW.removed_at
    WHERE level = 3 AND id IN (SELECT l.fact_id FROM fact_sources l JOIN spans s ON s.id = l.span_id
        WHERE l.supports = 1 AND s.document_id = NEW.id);
    UPDATE fact_sources SET supports = 0
    WHERE supports = 1 AND span_id IN (SELECT id FROM spans WHERE document_id = NEW.id);
END;

CREATE TRIGGER deleted_sources_support_no_fact AFTER DELETE ON fact_sources WHEN OLD.supports = 1
BEGIN
    INSERT INTO fact_events (fact_id, old_level, new_level, reason, created_by, created_at)
    SELECT id, level, 2, 'document_removed', 'lumen', CAST(strftime('%s', 'now') AS INTEGER) * 1000
    FROM facts WHERE id = OLD.fact_id AND level = 3;
    UPDATE facts SET level = 2, verified_at = NULL, updated_at = CAST(strftime('%s', 'now') AS INTEGER) * 1000
    WHERE id = OLD.fact_id AND level = 3;
END;
