-- Keyword search index for published package discovery.
-- The table mirrors searchable package fields and is maintained by triggers.
CREATE VIRTUAL TABLE packages_fts USING fts5(
    id UNINDEXED,
    name,
    description,
    category,
    tags,
    compatibility,
    content,
    content='packages',
    content_rowid='rowid'
);

INSERT INTO packages_fts(rowid, id, name, description, category, tags, compatibility, content)
SELECT rowid, id, name, description, category, tags, compatibility, content
FROM packages;

CREATE TRIGGER packages_ai AFTER INSERT ON packages BEGIN
    INSERT INTO packages_fts(rowid, id, name, description, category, tags, compatibility, content)
    VALUES (new.rowid, new.id, new.name, new.description, new.category, new.tags, new.compatibility, new.content);
END;

CREATE TRIGGER packages_ad AFTER DELETE ON packages BEGIN
    INSERT INTO packages_fts(packages_fts, rowid, id, name, description, category, tags, compatibility, content)
    VALUES ('delete', old.rowid, old.id, old.name, old.description, old.category, old.tags, old.compatibility, old.content);
END;

CREATE TRIGGER packages_au AFTER UPDATE ON packages BEGIN
    INSERT INTO packages_fts(packages_fts, rowid, id, name, description, category, tags, compatibility, content)
    VALUES ('delete', old.rowid, old.id, old.name, old.description, old.category, old.tags, old.compatibility, old.content);
    INSERT INTO packages_fts(rowid, id, name, description, category, tags, compatibility, content)
    VALUES (new.rowid, new.id, new.name, new.description, new.category, new.tags, new.compatibility, new.content);
END;
