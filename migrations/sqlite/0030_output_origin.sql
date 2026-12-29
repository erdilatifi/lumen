ALTER TABLE output_versions ADD COLUMN checked TEXT NOT NULL DEFAULT 'not_checked'
    CHECK (checked IN ('not_checked', 'partly_checked', 'checked'));
ALTER TABLE output_versions ADD COLUMN llm_policy TEXT
    CHECK (llm_policy IN ('no_llm', 'local_only', 'ask_each_time', 'remote_allowed'));
