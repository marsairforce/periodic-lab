ALTER TABLE molecules ADD COLUMN model_source TEXT;
UPDATE molecules SET model_source = 'pubchem' WHERE sdf_3d IS NOT NULL AND sdf_3d <> '';
