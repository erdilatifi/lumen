ALTER TABLE review_items ADD COLUMN difficulty_band INTEGER;
CREATE INDEX IF NOT EXISTS review_items_by_band ON review_items(labeller_id, stream, difficulty_band);
