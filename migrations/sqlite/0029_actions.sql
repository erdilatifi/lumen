CREATE TABLE actions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id),
    task_id TEXT NOT NULL,
    tool TEXT NOT NULL,
    target TEXT NOT NULL,
    class TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    brings_outside_text INTEGER NOT NULL,
    state TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    owner_id TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    expires_at INTEGER,
    decided_by TEXT,
    decided_at INTEGER,
    started_at INTEGER,
    ended_at INTEGER
);
CREATE INDEX actions_by_task ON actions (workspace_id, project_id, task_id);
CREATE INDEX actions_open ON actions (owner_id) WHERE state IN ('proposed', 'waiting', 'approved', 'running');
