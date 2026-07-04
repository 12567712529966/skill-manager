-- Add package lifecycle status and published_at columns.
-- Existing rows default to 'draft' with no published_at.
ALTER TABLE packages ADD COLUMN status TEXT NOT NULL DEFAULT 'draft';
ALTER TABLE packages ADD COLUMN published_at TEXT NULL;
