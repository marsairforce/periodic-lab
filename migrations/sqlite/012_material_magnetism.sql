ALTER TABLE materials ADD COLUMN magnetic_ordering TEXT;             -- Materials Project code: FM, AFM, FiM, NM
ALTER TABLE materials ADD COLUMN total_magnetization DOUBLE PRECISION; -- Bohr magnetons per formula unit (DFT)
