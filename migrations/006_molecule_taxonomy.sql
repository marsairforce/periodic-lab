-- family: one chemical class per molecule. tags: comma-separated, lowercase, no spaces after commas.
ALTER TABLE molecules ADD COLUMN family TEXT;
ALTER TABLE molecules ADD COLUMN tags TEXT;
CREATE INDEX IF NOT EXISTS idx_molecules_family ON molecules(family);
