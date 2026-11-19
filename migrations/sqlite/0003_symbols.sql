CREATE TABLE IF NOT EXISTS symbols (
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    start INTEGER NOT NULL,
    head_end INTEGER NOT NULL,
    end INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS symbols_span ON symbols(document_id, revision, start);
CREATE INDEX IF NOT EXISTS symbols_name ON symbols(name);

CREATE TABLE IF NOT EXISTS symbol_scans (
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    PRIMARY KEY (document_id, revision)
);
