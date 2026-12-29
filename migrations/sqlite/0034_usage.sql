CREATE TABLE model_usage (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    connection_id TEXT,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER,
    output_tokens INTEGER,
    price_input REAL,
    price_output REAL,
    cost_usd REAL,
    counted INTEGER NOT NULL,
    estimated INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX model_usage_by_time ON model_usage (workspace_id, created_at);

CREATE TABLE spending_limits (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    connection_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    period TEXT NOT NULL CHECK (period IN ('day', 'month')),
    amount_usd REAL NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('stop', 'warn')),
    PRIMARY KEY (connection_id, period)
);
