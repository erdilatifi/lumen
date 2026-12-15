CREATE TABLE IF NOT EXISTS claims (
    id TEXT PRIMARY KEY,
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    collection_id TEXT,
    sentence_index INTEGER NOT NULL,
    claim_text TEXT NOT NULL,
    claim_hash TEXT NOT NULL,
    evidence TEXT NOT NULL,
    evidence_hash TEXT NOT NULL,
    verdict TEXT NOT NULL,
    score REAL NOT NULL,
    scores TEXT NOT NULL,
    model_id TEXT NOT NULL,
    backend TEXT NOT NULL,
    lumen_version TEXT NOT NULL,
    artefacts TEXT NOT NULL,
    audit_p REAL NOT NULL DEFAULT 0,
    active_p REAL NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS claims_by_trace ON claims(trace_id);
CREATE INDEX IF NOT EXISTS claims_by_collection ON claims(collection_id, created_at);
CREATE INDEX IF NOT EXISTS claims_by_claim_hash ON claims(claim_hash);

CREATE TABLE IF NOT EXISTS labellers (
    id TEXT PRIMARY KEY,
    principal TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS judgements (
    id TEXT PRIMARY KEY,
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    labeller_id TEXT NOT NULL REFERENCES labellers(id),
    label TEXT NOT NULL,
    label_type TEXT NOT NULL,
    review_mode TEXT NOT NULL,
    stream TEXT NOT NULL,
    reason TEXT,
    span TEXT,
    seconds REAL,
    shown TEXT NOT NULL,
    consent TEXT NOT NULL DEFAULT 'local',
    consent_at INTEGER,
    licence TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS judgements_by_claim ON judgements(claim_id);
CREATE INDEX IF NOT EXISTS judgements_by_labeller ON judgements(labeller_id);

CREATE TABLE IF NOT EXISTS signals (
    id TEXT PRIMARY KEY,
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    claim_id TEXT,
    chunk_id TEXT,
    kind TEXT NOT NULL,
    position INTEGER,
    explored INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS signals_by_trace ON signals(trace_id);
CREATE INDEX IF NOT EXISTS signals_by_claim ON signals(claim_id);

CREATE TABLE IF NOT EXISTS artefacts (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    scope TEXT NOT NULL,
    parent_id TEXT,
    base_model TEXT NOT NULL,
    train_labels_hash TEXT NOT NULL,
    status TEXT NOT NULL,
    gate_report TEXT,
    path TEXT,
    created_at INTEGER NOT NULL,
    status_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS holdouts (
    id TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    claim_ids TEXT NOT NULL,
    queries_used INTEGER NOT NULL DEFAULT 0,
    query_budget INTEGER NOT NULL,
    retired_at INTEGER
);
