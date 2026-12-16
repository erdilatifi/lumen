CREATE TABLE IF NOT EXISTS share_consents (
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    labeller_id TEXT NOT NULL REFERENCES labellers(id) ON DELETE CASCADE,
    content_hash TEXT NOT NULL,
    redactions TEXT NOT NULL,
    licence TEXT NOT NULL,
    consented_at INTEGER NOT NULL,
    PRIMARY KEY (claim_id, labeller_id)
);

CREATE TABLE IF NOT EXISTS share_ledger (
    record_id TEXT PRIMARY KEY,
    claim_id TEXT NOT NULL,
    package_id TEXT NOT NULL,
    licence TEXT NOT NULL,
    packaged_at INTEGER NOT NULL,
    withdraw_requested_at INTEGER,
    withdrawal_id TEXT
);
CREATE INDEX IF NOT EXISTS share_ledger_by_claim ON share_ledger(claim_id);
