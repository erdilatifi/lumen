CREATE TABLE connections (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    provider TEXT NOT NULL,
    method TEXT NOT NULL,
    label TEXT NOT NULL,
    base_url TEXT,
    secret_ref TEXT UNIQUE,
    status TEXT NOT NULL DEFAULT 'unchecked',
    last_checked_at INTEGER,
    capabilities TEXT NOT NULL DEFAULT '{}',
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX connections_by_workspace ON connections (workspace_id, created_at);
