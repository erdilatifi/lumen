ALTER TABLE artefacts ADD COLUMN payload TEXT NOT NULL DEFAULT '{}';

CREATE TABLE champions (
    scope TEXT NOT NULL,
    kind TEXT NOT NULL,
    artefact_id TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    boost_until INTEGER,
    reverted_at INTEGER,
    reverted_cut REAL,
    PRIMARY KEY (scope, kind)
);

CREATE TABLE learn_events (
    id TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    kind TEXT NOT NULL,
    detail TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX learn_events_scope ON learn_events (scope, created_at);

CREATE TABLE regression_cases (
    claim_id TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    artefact_id TEXT,
    created_at INTEGER NOT NULL
);
