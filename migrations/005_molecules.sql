CREATE TABLE IF NOT EXISTS molecules (
    cid BIGINT PRIMARY KEY,
    name TEXT NOT NULL,
    iupac_name TEXT,
    formula TEXT NOT NULL,
    molecular_weight DOUBLE PRECISION,
    smiles TEXT NOT NULL,
    inchikey TEXT,
    sdf_3d TEXT
);
CREATE INDEX IF NOT EXISTS idx_molecules_name ON molecules(name);
