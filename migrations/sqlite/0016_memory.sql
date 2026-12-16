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

CREATE TABLE IF NOT EXISTS probe_attempts (
    claim_id TEXT PRIMARY KEY REFERENCES claims(id) ON DELETE CASCADE,
    made INTEGER NOT NULL,
    attempted_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS memory_gates (
    scope TEXT PRIMARY KEY,
    applies INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    losses INTEGER NOT NULL,
    e_value REAL NOT NULL,
    switches INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS leases (
    name TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);
