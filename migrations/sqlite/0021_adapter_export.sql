CREATE TABLE IF NOT EXISTS adapter_exports (
    data_sha256 TEXT PRIMARY KEY,
    trace_ids TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
