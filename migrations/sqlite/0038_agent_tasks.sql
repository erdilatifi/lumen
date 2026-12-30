CREATE TABLE project_folders (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    path TEXT NOT NULL,
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL
);

CREATE TABLE agent_tasks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    question_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    answer_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    request_id TEXT NOT NULL,
    connection_id TEXT NOT NULL,
    model TEXT NOT NULL,
    folder TEXT,
    state TEXT NOT NULL CHECK (state IN ('running', 'ended', 'interrupted')),
    ending TEXT,
    note TEXT NOT NULL DEFAULT '',
    stop_requested INTEGER NOT NULL DEFAULT 0,
    max_steps INTEGER NOT NULL,
    max_seconds INTEGER NOT NULL,
    max_tokens INTEGER NOT NULL,
    max_micro_dollars INTEGER,
    steps INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    owner_id TEXT NOT NULL,
    heartbeat_at INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    ended_at INTEGER,
    UNIQUE (workspace_id, created_by, request_id)
);
CREATE UNIQUE INDEX agent_tasks_running ON agent_tasks (conversation_id) WHERE state = 'running';
CREATE INDEX agent_tasks_by_project ON agent_tasks (workspace_id, project_id);
