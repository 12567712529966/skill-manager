-- Store optional source metadata for installed external packages.
-- JSON keeps the first install slice narrow while preserving the public Package shape.
ALTER TABLE packages ADD COLUMN upstream TEXT NULL;
