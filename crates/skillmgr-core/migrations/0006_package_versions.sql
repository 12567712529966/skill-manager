-- Immutable published package snapshots. The current `packages` row remains
-- the editable/read model for this MVP slice, while this table records each
-- published version for pinning and rollback features.
CREATE TABLE package_versions (
    package_id    TEXT NOT NULL,
    version       TEXT NOT NULL,
    package_json  TEXT NOT NULL,
    published_at  TEXT NOT NULL,
    PRIMARY KEY (package_id, version),
    FOREIGN KEY (package_id) REFERENCES packages(id)
);
