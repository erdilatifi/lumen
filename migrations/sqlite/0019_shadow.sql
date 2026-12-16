CREATE TABLE IF NOT EXISTS shadow_scores (
    artefact_id TEXT NOT NULL,
    claim_id TEXT NOT NULL REFERENCES claims(id) ON DELETE CASCADE,
    champion_score REAL,
    candidate_score REAL,
    champion_supported INTEGER,
    candidate_supported INTEGER,
    flip INTEGER NOT NULL DEFAULT 0,
    scored_at INTEGER NOT NULL,
    PRIMARY KEY (artefact_id, claim_id)
);
CREATE INDEX IF NOT EXISTS shadow_scores_by_claim ON shadow_scores(claim_id);
