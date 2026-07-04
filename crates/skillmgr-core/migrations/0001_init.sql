-- Initial registry schema. The packages table holds canonical package metadata;
-- only the columns needed for a runnable skeleton are present in this slice.
CREATE TABLE packages (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    package_type TEXT NOT NULL,
    category     TEXT NOT NULL,
    version      TEXT NOT NULL,
    scope        TEXT NOT NULL,
    created_at   TEXT NOT NULL
);
