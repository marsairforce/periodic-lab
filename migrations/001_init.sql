CREATE TABLE IF NOT EXISTS elements (
    atomic_number INTEGER PRIMARY KEY,
    symbol VARCHAR(4) NOT NULL UNIQUE,
    name VARCHAR(64) NOT NULL,
    atomic_mass DOUBLE PRECISION,
    category VARCHAR(64),
    period INTEGER NOT NULL,
    group_num INTEGER,
    block VARCHAR(4),
    standard_state VARCHAR(32),
    electron_configuration TEXT,
    electronegativity DOUBLE PRECISION,
    atomic_radius DOUBLE PRECISION,
    ionization_energy DOUBLE PRECISION,
    density DOUBLE PRECISION,
    melting_point DOUBLE PRECISION,
    boiling_point DOUBLE PRECISION,
    magnetic_ordering VARCHAR(64),
    cpk_hex VARCHAR(16),
    summary TEXT,
    image_url TEXT
);

CREATE INDEX IF NOT EXISTS idx_elements_category ON elements(category);
CREATE INDEX IF NOT EXISTS idx_elements_period_group ON elements(period, group_num);

