CREATE TABLE outputs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    current_version_id TEXT NOT NULL REFERENCES output_versions(id) DEFERRABLE INITIALLY DEFERRED,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE INDEX outputs_by_project ON outputs (workspace_id, project_id, updated_at);
CREATE INDEX outputs_by_conversation ON outputs (conversation_id);

CREATE TABLE output_versions (
    id TEXT PRIMARY KEY,
    output_id TEXT NOT NULL REFERENCES outputs(id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    content TEXT NOT NULL,
    made_by TEXT NOT NULL,
    message_id TEXT REFERENCES messages(id) ON DELETE SET NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (output_id, number)
);
CREATE INDEX output_versions_by_message ON output_versions (message_id);
