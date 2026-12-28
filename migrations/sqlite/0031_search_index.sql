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
SELECT workspace_id, 'conversation', id FROM conversations ORDER BY updated_at;
INSERT INTO search_entries (workspace_id, kind, item_id)
SELECT workspace_id, 'output', id FROM outputs ORDER BY updated_at;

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

CREATE TRIGGER search_changed_version AFTER UPDATE OF content ON output_versions
WHEN NEW.content IS NOT OLD.content
BEGIN
    UPDATE search_entries SET stale = 1 WHERE kind = 'output' AND item_id = NEW.output_id;
END;
