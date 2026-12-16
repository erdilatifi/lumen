CREATE INDEX IF NOT EXISTS claims_by_memory_key ON claims(claim_hash, evidence_hash);

CREATE TABLE IF NOT EXISTS near_vectors (
    claim_id TEXT PRIMARY KEY REFERENCES claims(id) ON DELETE CASCADE,
    model_id TEXT NOT NULL,
    vector BLOB NOT NULL,
    support REAL,
    distance REAL,
    neighbours INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS probes (
    id TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    text TEXT NOT NULL,
    model_id TEXT,
    score REAL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS probes_by_scope ON probes(scope);
