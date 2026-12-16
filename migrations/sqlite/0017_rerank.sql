CREATE TABLE IF NOT EXISTS retrieval_exposures (
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    chunk_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    start_char INTEGER NOT NULL,
    end_char INTEGER NOT NULL,
    source_tag TEXT,
    position INTEGER,
    base REAL NOT NULL,
    features TEXT NOT NULL,
    explored INTEGER NOT NULL DEFAULT 0,
    pair INTEGER,
    swapped INTEGER NOT NULL DEFAULT 0,
    tier INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (trace_id, chunk_id)
);
CREATE INDEX IF NOT EXISTS exposures_by_chunk ON retrieval_exposures(chunk_id);

CREATE TABLE IF NOT EXISTS chunk_support (
    chunk_id TEXT PRIMARY KEY,
    supported INTEGER NOT NULL,
    shown INTEGER NOT NULL
);
