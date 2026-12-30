CREATE TABLE repo_tasks (
    task_id TEXT PRIMARY KEY REFERENCES agent_tasks(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    repository_id TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
    branch TEXT,
    base_commit TEXT,
    CHECK ((branch IS NULL) = (base_commit IS NULL))
);
CREATE INDEX repo_tasks_by_repository ON repo_tasks (repository_id);

CREATE TABLE check_runs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    task_id TEXT NOT NULL REFERENCES repo_tasks(task_id) ON DELETE CASCADE,
    command_id TEXT NOT NULL,
    argv TEXT NOT NULL,
    content_before TEXT NOT NULL,
    content_after TEXT,
    ending TEXT,
    exit_code INTEGER,
    output TEXT NOT NULL DEFAULT '',
    started_at INTEGER NOT NULL,
    ended_at INTEGER
);
CREATE INDEX check_runs_by_task ON check_runs (task_id, command_id);
