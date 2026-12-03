-- Portable across SQLite and PostgreSQL: BIGINT / DOUBLE PRECISION / TEXT only,
-- so the sqlx `Any` driver decodes identically on both.
CREATE TABLE IF NOT EXISTS elements (
    atomic_number BIGINT PRIMARY KEY,
    symbol TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    atomic_mass DOUBLE PRECISION,
    category TEXT,
    period BIGINT NOT NULL,
    group_num BIGINT,
    block TEXT,
    standard_state TEXT,
    electron_configuration TEXT,
    electronegativity DOUBLE PRECISION,
    atomic_radius DOUBLE PRECISION,
    ionization_energy DOUBLE PRECISION,
    electron_affinity DOUBLE PRECISION,
    oxidation_states TEXT,
    density DOUBLE PRECISION,
    melting_point DOUBLE PRECISION,
    boiling_point DOUBLE PRECISION,
    year_discovered TEXT,
    cpk_hex TEXT,
    summary TEXT,
    image_url TEXT
);

CREATE INDEX IF NOT EXISTS idx_elements_category ON elements(category);
CREATE INDEX IF NOT EXISTS idx_elements_period_group ON elements(period, group_num);
