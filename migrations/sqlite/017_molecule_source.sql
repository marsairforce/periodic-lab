-- Where a molecule row came from: 'seed' (bundled name list only, negative CID),
-- 'snapshot' (bundled PubChem snapshot: real CID/formula/SMILES, no 3D conformer fetched),
-- 'pubchem' (enriched by import-molecules, which also tries for a 3D conformer).
ALTER TABLE molecules ADD COLUMN source TEXT;
UPDATE molecules SET source = 'pubchem' WHERE cid > 0;
UPDATE molecules SET source = 'seed' WHERE cid < 0;
