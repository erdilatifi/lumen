CREATE TABLE IF NOT EXISTS collections (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    llm_policy TEXT NOT NULL DEFAULT 'local_only',
    default_index_id TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    uri TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    language TEXT,
    content_hash TEXT NOT NULL,
    text TEXT NOT NULL,
    char_len INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (collection_id, uri)
);

CREATE TABLE IF NOT EXISTS indexes (
    id TEXT PRIMARY KEY,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    chunker TEXT NOT NULL,
    chunker_hash TEXT NOT NULL,
    embedder TEXT NOT NULL,
    backend TEXT NOT NULL,
    dim INTEGER NOT NULL,
    status TEXT NOT NULL,
    config TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (collection_id, chunker_hash, embedder, backend)
);

CREATE TABLE IF NOT EXISTS chunks (
    pk INTEGER PRIMARY KEY AUTOINCREMENT,
    index_id TEXT NOT NULL REFERENCES indexes(id) ON DELETE CASCADE,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    start INTEGER NOT NULL,
    "end" INTEGER NOT NULL,
    heading_path TEXT NOT NULL,
    text TEXT NOT NULL,
    tokens INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS chunks_by_document ON chunks (index_id, document_id, ordinal);

CREATE TABLE IF NOT EXISTS embedding_cache (
    embedder TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    vector BLOB NOT NULL,
    PRIMARY KEY (embedder, content_hash)
);

CREATE TABLE IF NOT EXISTS traces (
    id TEXT PRIMARY KEY,
    collection_id TEXT,
    index_id TEXT,
    kind TEXT NOT NULL,
    origin TEXT NOT NULL,
    query TEXT NOT NULL,
    answer TEXT,
    abstained INTEGER NOT NULL DEFAULT 0,
    confidence REAL,
    coverage REAL,
    top_score REAL,
    generator TEXT,
    timings TEXT NOT NULL,
    hits TEXT NOT NULL,
    sources TEXT NOT NULL,
    claims TEXT NOT NULL,
    abstain TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS traces_by_time ON traces (created_at DESC);

CREATE TABLE IF NOT EXISTS feedback (
    id TEXT PRIMARY KEY,
    trace_id TEXT NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    verdict TEXT NOT NULL,
    note TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS projections (
    index_id TEXT NOT NULL REFERENCES indexes(id) ON DELETE CASCADE,
    method TEXT NOT NULL,
    chunk_pks BLOB NOT NULL,
    positions BLOB NOT NULL,
    assignment BLOB NOT NULL,
    bounds TEXT NOT NULL,
    clusters TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (index_id, method)
);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    collection_id TEXT,
    status TEXT NOT NULL,
    progress REAL NOT NULL DEFAULT 0,
    message TEXT,
    idempotency_key TEXT UNIQUE,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS eval_sets (
    id TEXT PRIMARY KEY,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE (collection_id, name)
);

CREATE TABLE IF NOT EXISTS eval_cases (
    id TEXT PRIMARY KEY,
    eval_set_id TEXT NOT NULL REFERENCES eval_sets(id) ON DELETE CASCADE,
    question TEXT NOT NULL,
    answer TEXT,
    gold_spans TEXT NOT NULL,
    anchors TEXT NOT NULL,
    kind TEXT NOT NULL,
    source TEXT NOT NULL,
    split TEXT NOT NULL DEFAULT 'test',
    stale INTEGER NOT NULL DEFAULT 0,
    review TEXT NOT NULL DEFAULT 'pending',
    trace_id TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS pipeline_configs (
    name TEXT PRIMARY KEY,
    yaml TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS prompts (
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    body TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (name, version)
);

CREATE TABLE IF NOT EXISTS experiments (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    collection_id TEXT,
    eval_set_id TEXT,
    stage TEXT NOT NULL,
    data_source TEXT NOT NULL,
    notes TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS run_results (
    id TEXT PRIMARY KEY,
    experiment_id TEXT NOT NULL REFERENCES experiments(id) ON DELETE CASCADE,
    config_name TEXT NOT NULL,
    config TEXT NOT NULL,
    metrics TEXT NOT NULL,
    intervals TEXT NOT NULL,
    latency_p50_ms REAL,
    latency_p95_ms REAL,
    cost REAL,
    per_case TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS api_keys (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    prefix TEXT NOT NULL,
    hash TEXT NOT NULL UNIQUE,
    revoked INTEGER NOT NULL DEFAULT 0,
    last_used_at INTEGER,
    created_at INTEGER NOT NULL
);
