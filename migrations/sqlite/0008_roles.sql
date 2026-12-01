ALTER TABLE api_keys ADD COLUMN role TEXT NOT NULL DEFAULT 'editor';
UPDATE api_keys SET role = 'admin' WHERE groups LIKE '%"*"%';
