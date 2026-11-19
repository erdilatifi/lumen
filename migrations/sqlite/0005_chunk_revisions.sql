CREATE TABLE IF NOT EXISTS chunk_revisions (
    pk INTEGER PRIMARY KEY,
    index_id TEXT NOT NULL REFERENCES indexes(id) ON DELETE CASCADE,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    start INTEGER NOT NULL,
    "end" INTEGER NOT NULL,
    heading_path TEXT NOT NULL,
    text TEXT NOT NULL,
    tokens INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS chunk_revisions_document ON chunk_revisions (index_id, document_id, revision);
