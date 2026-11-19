ALTER TABLE collections ADD COLUMN read_groups TEXT NOT NULL DEFAULT '[]';
ALTER TABLE api_keys ADD COLUMN groups TEXT NOT NULL DEFAULT '[]';
UPDATE api_keys SET groups = '["*"]';
