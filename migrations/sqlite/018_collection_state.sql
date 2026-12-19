-- Settings/import-export bookkeeping: baseline hash of each collection as last
-- seeded/reloaded/exported, hash of its seed files then, and timestamps.
-- Dirty = current DB hash differs from baseline_hash.
CREATE TABLE IF NOT EXISTS collection_state (
    name TEXT PRIMARY KEY,
    baseline_hash TEXT,
    file_hash TEXT,
    last_export TEXT,
    last_reload TEXT
);
