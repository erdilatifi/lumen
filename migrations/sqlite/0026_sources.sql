ALTER TABLE documents ADD COLUMN removed_at INTEGER;
CREATE INDEX documents_removed ON documents (collection_id) WHERE removed_at IS NOT NULL;

CREATE TABLE sources (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    location TEXT NOT NULL,
    include TEXT NOT NULL DEFAULT '[]',
    exclude TEXT NOT NULL DEFAULT '[]',
    watch INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'waiting',
    trust TEXT NOT NULL,
    last_sync_at INTEGER,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX sources_by_project ON sources (workspace_id, project_id, created_at);
CREATE INDEX sources_by_collection ON sources (collection_id);

CREATE TABLE source_items (
    source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    size INTEGER,
    modified_at INTEGER,
    content_hash TEXT,
    source_date INTEGER,
    state TEXT NOT NULL,
    reason TEXT,
    PRIMARY KEY (source_id, path)
);
CREATE INDEX source_items_by_document ON source_items (document_id);

CREATE TABLE sync_runs (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    added INTEGER NOT NULL DEFAULT 0,
    changed INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX sync_runs_by_source ON sync_runs (source_id, started_at);
