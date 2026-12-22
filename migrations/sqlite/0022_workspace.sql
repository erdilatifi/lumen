CREATE TABLE workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    name TEXT NOT NULL,
    goal TEXT NOT NULL DEFAULT '',
    instructions TEXT NOT NULL DEFAULT '',
    llm_policy TEXT NOT NULL DEFAULT 'local_only',
    default_connection_id TEXT,
    status TEXT NOT NULL DEFAULT 'active',
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE INDEX projects_by_workspace ON projects (workspace_id, created_at);

CREATE TABLE project_collections (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    access TEXT NOT NULL,
    PRIMARY KEY (project_id, collection_id)
);
CREATE INDEX project_collections_by_collection ON project_collections (collection_id);

ALTER TABLE collections ADD COLUMN workspace_id TEXT NOT NULL DEFAULT 'local';
ALTER TABLE collections ADD COLUMN display_name TEXT;

INSERT INTO workspaces (id, name, created_by, created_at, updated_at)
SELECT 'local', 'Local', 'owner', now, now
FROM (SELECT CAST(strftime('%s', 'now') AS INTEGER) * 1000 AS now);

INSERT INTO projects (id, workspace_id, name, created_by, created_at, updated_at)
SELECT 'default', 'local', 'My work', 'owner', created_at, created_at FROM workspaces WHERE id = 'local';

INSERT INTO project_collections (project_id, collection_id, access)
SELECT 'default', id, 'write' FROM collections;
