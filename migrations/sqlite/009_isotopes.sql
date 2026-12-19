CREATE TABLE IF NOT EXISTS isotopes (
    atomic_number BIGINT NOT NULL,
    mass_number BIGINT NOT NULL,
    label TEXT NOT NULL,
    atomic_mass DOUBLE PRECISION NOT NULL,
    abundance DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (atomic_number, mass_number)
);
