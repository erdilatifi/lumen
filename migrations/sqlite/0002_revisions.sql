CREATE TABLE IF NOT EXISTS document_revisions (
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    content_hash TEXT NOT NULL,
    text TEXT NOT NULL,
    char_len INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (document_id, revision)
);

ALTER TABLE documents ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
ALTER TABLE chunks ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;

INSERT OR IGNORE INTO document_revisions (document_id, revision, content_hash, text, char_len, created_at)
SELECT id, 1, content_hash, text, char_len, updated_at FROM documents;

UPDATE eval_cases SET gold_spans = (
    SELECT json_group_array(json(json_set(value, '$.revision', 1))) FROM json_each(eval_cases.gold_spans)
) WHERE json_valid(gold_spans) AND json_array_length(gold_spans) > 0;
