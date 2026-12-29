ALTER TABLE output_versions ADD COLUMN restored_from TEXT REFERENCES output_versions(id) ON DELETE SET NULL;
ALTER TABLE signals ADD COLUMN by_viewer INTEGER;

CREATE TABLE learning_promotions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    artefact_id TEXT NOT NULL REFERENCES artefacts(id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('promoted', 'undone')),
    score_before REAL NOT NULL,
    score_after REAL NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX learning_promotions_by_project ON learning_promotions (workspace_id, project_id, created_at);

CREATE INDEX exposures_by_document ON retrieval_exposures (document_id);
CREATE INDEX output_versions_by_restored ON output_versions (restored_from) WHERE restored_from IS NOT NULL;

CREATE VIEW learning_signals AS
SELECT f.workspace_id, f.project_id, 'fact_' || e.reason AS kind, f.id AS subject_id, e.created_at
FROM fact_events e
JOIN facts f ON f.id = e.fact_id
JOIN projects p ON p.id = f.project_id AND p.deleted_at IS NULL
WHERE e.reason IN ('confirmed', 'verified', 'corrected', 'replaced', 'revoked') AND e.created_by <> 'lumen'
UNION ALL
SELECT c.workspace_id, c.project_id, s.kind, coalesce(s.claim_id, s.chunk_id), s.created_at
FROM signals s
JOIN message_traces t ON t.trace_id = s.trace_id
JOIN messages m ON m.id = t.message_id
JOIN conversations c ON c.id = m.conversation_id AND c.deleted_at IS NULL
JOIN projects p ON p.id = c.project_id AND p.deleted_at IS NULL
WHERE s.kind IN ('app_confirm', 'app_dispute', 'open_source', 'copy_span') AND s.by_viewer = 0
UNION ALL
SELECT o.workspace_id, o.project_id, 'version_restored', v.restored_from, v.created_at
FROM output_versions v
JOIN outputs o ON o.id = v.output_id AND o.deleted_at IS NULL
JOIN projects p ON p.id = o.project_id AND p.deleted_at IS NULL
WHERE v.restored_from IS NOT NULL;

CREATE TRIGGER removed_documents_keep_no_signal AFTER UPDATE OF removed_at ON documents
WHEN OLD.removed_at IS NULL AND NEW.removed_at IS NOT NULL
BEGIN
    DELETE FROM signals WHERE kind IN ('app_confirm', 'app_dispute') AND claim_id IN (SELECT e.claim_id
        FROM spans s JOIN claim_evidence e ON e.span_id = s.id WHERE s.document_id = NEW.id);
    DELETE FROM signals WHERE id IN (SELECT g.id FROM retrieval_exposures e
        JOIN signals g ON g.trace_id = e.trace_id AND g.chunk_id = e.chunk_id
        WHERE e.document_id = NEW.id AND g.kind IN ('open_source', 'copy_span'));
END;

CREATE TRIGGER deleted_documents_keep_no_signal BEFORE DELETE ON documents
BEGIN
    DELETE FROM signals WHERE kind IN ('app_confirm', 'app_dispute') AND claim_id IN (SELECT e.claim_id
        FROM spans s JOIN claim_evidence e ON e.span_id = s.id WHERE s.document_id = OLD.id);
    DELETE FROM signals WHERE id IN (SELECT g.id FROM retrieval_exposures e
        JOIN signals g ON g.trace_id = e.trace_id AND g.chunk_id = e.chunk_id
        WHERE e.document_id = OLD.id AND g.kind IN ('open_source', 'copy_span'));
END;

CREATE TRIGGER deleted_conversations_keep_no_signal AFTER UPDATE OF deleted_at ON conversations
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM signals WHERE trace_id IN (SELECT t.trace_id FROM messages m
        JOIN message_traces t ON t.message_id = m.id WHERE m.conversation_id = NEW.id);
END;

CREATE TRIGGER deleted_results_keep_no_signal AFTER UPDATE OF deleted_at ON outputs
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    UPDATE output_versions SET restored_from = NULL WHERE output_id = NEW.id;
END;

CREATE TRIGGER deleted_projects_keep_no_signal AFTER UPDATE OF deleted_at ON projects
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM signals WHERE trace_id IN (SELECT t.trace_id FROM conversations c
        JOIN messages m ON m.conversation_id = c.id
        JOIN message_traces t ON t.message_id = m.id WHERE c.workspace_id = NEW.workspace_id AND c.project_id = NEW.id);
    UPDATE output_versions SET restored_from = NULL
    WHERE output_id IN (SELECT id FROM outputs WHERE workspace_id = NEW.workspace_id AND project_id = NEW.id);
    DELETE FROM learning_promotions WHERE workspace_id = NEW.workspace_id AND project_id = NEW.id;
END;
