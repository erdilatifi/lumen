CREATE TABLE scheduled_tasks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id),
    owner_id TEXT NOT NULL,
    created_by TEXT NOT NULL,
    instruction TEXT NOT NULL,
    provider TEXT NOT NULL,
    repeats TEXT NOT NULL,
    time_zone TEXT NOT NULL,
    starts_at INTEGER NOT NULL,
    next_run_at INTEGER,
    max_seconds INTEGER NOT NULL CHECK (max_seconds > 0),
    max_tokens INTEGER NOT NULL CHECK (max_tokens > 0),
    enabled INTEGER NOT NULL DEFAULT 0,
    running_until INTEGER NOT NULL DEFAULT 0,
    last_run_at INTEGER,
    last_note TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX scheduled_tasks_by_project ON scheduled_tasks (workspace_id, project_id);
CREATE INDEX scheduled_tasks_due ON scheduled_tasks (next_run_at) WHERE enabled = 1;
