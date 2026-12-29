CREATE TABLE search_entries (
    number INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    kind TEXT NOT NULL CHECK (kind IN ('conversation', 'output')),
    item_id TEXT NOT NULL,
    stale INTEGER NOT NULL DEFAULT 1,
    UNIQUE (kind, item_id)
);
CREATE INDEX search_entries_stale ON search_entries (workspace_id, number) WHERE stale = 1;

CREATE VIRTUAL TABLE search_words USING fts5(
    title, text, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);

INSERT INTO search_entries (workspace_id, kind, item_id)
SELECT c.workspace_id, 'conversation', c.id FROM conversations c JOIN projects p ON p.id = c.project_id
WHERE c.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY c.updated_at;
INSERT INTO search_entries (workspace_id, kind, item_id)
SELECT o.workspace_id, 'output', o.id FROM outputs o JOIN projects p ON p.id = o.project_id
WHERE o.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY o.updated_at;

CREATE TRIGGER search_new_conversation AFTER INSERT ON conversations
BEGIN
    INSERT INTO search_entries (workspace_id, kind, item_id) VALUES (NEW.workspace_id, 'conversation', NEW.id);
END;
CREATE TRIGGER search_renamed_conversation AFTER UPDATE OF title ON conversations
WHEN NEW.title IS NOT OLD.title
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'conversation' AND item_id = NEW.id;
END;
CREATE TRIGGER search_gone_conversation AFTER DELETE ON conversations
BEGIN
    DELETE FROM search_words WHERE rowid IN (
        SELECT number FROM search_entries WHERE kind = 'conversation' AND item_id = OLD.id);
    DELETE FROM search_entries WHERE kind = 'conversation' AND item_id = OLD.id;
END;

CREATE TRIGGER search_deleted_conversation AFTER UPDATE OF deleted_at ON conversations
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM search_words WHERE rowid IN (
        SELECT number FROM search_entries WHERE kind = 'conversation' AND item_id = NEW.id);
    DELETE FROM search_entries WHERE kind = 'conversation' AND item_id = NEW.id;
END;

CREATE TRIGGER search_new_message AFTER INSERT ON messages
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'conversation' AND item_id = NEW.conversation_id;
END;
CREATE TRIGGER search_changed_message AFTER UPDATE OF parts, conversation_id ON messages
WHEN NEW.parts IS NOT OLD.parts OR NEW.conversation_id IS NOT OLD.conversation_id
BEGIN
    UPDATE search_entries SET stale = 1
    WHERE kind = 'conversation' AND item_id IN (NEW.conversation_id, OLD.conversation_id);
END;
CREATE TRIGGER search_gone_message AFTER DELETE ON messages
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'conversation' AND item_id = OLD.conversation_id;
END;

CREATE TRIGGER search_new_output AFTER INSERT ON outputs
BEGIN
    INSERT INTO search_entries (workspace_id, kind, item_id) VALUES (NEW.workspace_id, 'output', NEW.id);
END;
CREATE TRIGGER search_changed_output AFTER UPDATE OF title, current_version_id ON outputs
WHEN NEW.title IS NOT OLD.title OR NEW.current_version_id IS NOT OLD.current_version_id
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'output' AND item_id = NEW.id;
END;
CREATE TRIGGER search_gone_output AFTER DELETE ON outputs
BEGIN
    DELETE FROM search_words WHERE rowid IN (
        SELECT number FROM search_entries WHERE kind = 'output' AND item_id = OLD.id);
    DELETE FROM search_entries WHERE kind = 'output' AND item_id = OLD.id;
END;

CREATE TRIGGER search_deleted_output AFTER UPDATE OF deleted_at ON outputs
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM search_words WHERE rowid IN (
        SELECT number FROM search_entries WHERE kind = 'output' AND item_id = NEW.id);
    DELETE FROM search_entries WHERE kind = 'output' AND item_id = NEW.id;
END;

CREATE TRIGGER search_changed_version AFTER UPDATE OF content ON output_versions
WHEN NEW.content IS NOT OLD.content
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'output' AND item_id = NEW.output_id;
END;

CREATE TRIGGER search_deleted_project AFTER UPDATE OF deleted_at ON projects
WHEN OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM search_words WHERE rowid IN (
        SELECT e.number FROM search_entries e JOIN conversations c ON c.id = e.item_id
        WHERE e.kind = 'conversation' AND c.project_id = NEW.id
        UNION ALL
        SELECT e.number FROM search_entries e JOIN outputs o ON o.id = e.item_id
        WHERE e.kind = 'output' AND o.project_id = NEW.id);
    DELETE FROM search_entries WHERE kind = 'conversation'
        AND item_id IN (SELECT id FROM conversations WHERE project_id = NEW.id);
    DELETE FROM search_entries WHERE kind = 'output'
        AND item_id IN (SELECT id FROM outputs WHERE project_id = NEW.id);
END;
