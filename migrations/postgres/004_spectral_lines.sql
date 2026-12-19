CREATE TABLE IF NOT EXISTS spectral_lines (
    symbol TEXT NOT NULL,
    wavelength_nm DOUBLE PRECISION NOT NULL,
    intensity DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (symbol, wavelength_nm)
);
