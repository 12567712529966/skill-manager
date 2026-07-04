-- Add canonical package model fields for the local read model.
-- tags is stored as a JSON array; compatibility and content are free text.
ALTER TABLE packages ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
ALTER TABLE packages ADD COLUMN compatibility TEXT NOT NULL DEFAULT '';
ALTER TABLE packages ADD COLUMN content TEXT NOT NULL DEFAULT '';
