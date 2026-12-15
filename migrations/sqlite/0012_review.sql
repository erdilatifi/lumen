ALTER TABLE claims ADD COLUMN asker TEXT;
ALTER TABLE judgements ADD COLUMN item_id TEXT;
ALTER TABLE judgements ADD COLUMN evidence_shown TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS labellers_by_principal ON labellers(principal) WHERE principal IS NOT NULL;
CREATE INDEX IF NOT EXISTS judgements_by_item ON judgements(item_id);

CREATE TABLE IF NOT EXISTS review_items (
    id TEXT PRIMARY KEY,
    labeller_id TEXT NOT NULL REFERENCES labellers(id),
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    stream TEXT NOT NULL,
    control_kind TEXT,
    control_truth TEXT,
    shown TEXT NOT NULL,
    served_at INTEGER NOT NULL,
    answered_at INTEGER,
    outcome TEXT
);
CREATE INDEX IF NOT EXISTS review_items_by_labeller ON review_items(labeller_id, answered_at);
CREATE INDEX IF NOT EXISTS review_items_by_claim ON review_items(claim_id);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
