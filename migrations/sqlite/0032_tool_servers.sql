CREATE TABLE tool_servers (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    name TEXT NOT NULL,
    route TEXT NOT NULL CHECK (route IN ('program', 'public_web', 'local_web')),
    place TEXT NOT NULL,
    secret_ref TEXT UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (workspace_id, name)
);

CREATE TABLE project_tool_servers (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    server_id TEXT NOT NULL REFERENCES tool_servers(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, server_id)
);
CREATE INDEX project_tool_servers_by_server ON project_tool_servers (server_id);

CREATE TABLE tool_approvals (
    server_id TEXT NOT NULL REFERENCES tool_servers(id) ON DELETE CASCADE,
    tool TEXT NOT NULL,
    digest TEXT NOT NULL,
    class TEXT,
    approved_by TEXT NOT NULL,
    approved_at INTEGER NOT NULL,
    PRIMARY KEY (server_id, tool)
);

CREATE TABLE skill_approvals (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    name TEXT NOT NULL,
    digest TEXT NOT NULL,
    approved_by TEXT NOT NULL,
    approved_at INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, name)
);
