CREATE TABLE IF NOT EXISTS glossary (
    slug TEXT PRIMARY KEY,
    term TEXT NOT NULL,
    category TEXT NOT NULL,
    definition TEXT NOT NULL,
    see_also TEXT NOT NULL DEFAULT ''
);
