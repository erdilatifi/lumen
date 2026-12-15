CREATE TABLE IF NOT EXISTS labeller_reliability (
    labeller_id TEXT PRIMARY KEY REFERENCES labellers(id) ON DELETE CASCADE,
    sensitivity REAL NOT NULL,
    specificity REAL NOT NULL,
    sensitivity_lo REAL NOT NULL,
    specificity_lo REAL NOT NULL,
    weight_sensitivity REAL NOT NULL,
    weight_specificity REAL NOT NULL,
    controls INTEGER NOT NULL,
    votes INTEGER NOT NULL,
    weighted INTEGER NOT NULL,
    run_id TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS claim_labels (
    claim_id TEXT PRIMARY KEY REFERENCES claims(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    supported INTEGER,
    posterior REAL NOT NULL,
    pessimistic REAL NOT NULL,
    votes INTEGER NOT NULL,
    blind_votes INTEGER NOT NULL,
    champion_supported INTEGER,
    run_id TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS claim_labels_by_status ON claim_labels(status);

CREATE TABLE IF NOT EXISTS label_runs (
    id TEXT PRIMARY KEY,
    summary TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
