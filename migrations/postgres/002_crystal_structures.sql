CREATE TABLE IF NOT EXISTS crystal_structures (
    symbol TEXT NOT NULL,
    label TEXT NOT NULL,
    cif TEXT NOT NULL,
    PRIMARY KEY (symbol, label)
);
