-- Solid-state materials (crystalline compounds) with a P1 CIF, imported from Materials Project.
CREATE TABLE IF NOT EXISTS materials (
    id TEXT PRIMARY KEY,                -- source id, e.g. mp-19717
    name TEXT NOT NULL,
    formula TEXT NOT NULL,
    family TEXT,
    tags TEXT,                          -- comma-separated, lowercase
    crystal_system TEXT,
    space_group TEXT,
    space_group_number BIGINT,
    nsites BIGINT,
    density DOUBLE PRECISION,           -- g/cm3
    band_gap DOUBLE PRECISION,          -- eV (DFT, typically underestimated)
    energy_above_hull DOUBLE PRECISION, -- eV/atom, 0 = thermodynamically stable
    source TEXT NOT NULL,
    cif TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_materials_family ON materials(family);
