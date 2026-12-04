//! Element abundance from `data/abundance.json` (built by `scripts/gen_abundance.py`):
//! `{ "O": { "crust_ppm": 461000, "ocean_mg_l": ..., "solar_ppma": ..., "human_ppm": ... }, ... }`.

use serde::Deserialize;
use sqlx::AnyPool;
use std::collections::BTreeMap;
use std::path::Path;

pub const DEFAULT_FILE: &str = "data/abundance.json";

#[derive(Deserialize, Default)]
pub struct Entry {
    pub crust_ppm: Option<f64>,
    pub ocean_mg_l: Option<f64>,
    pub solar_ppma: Option<f64>,
    pub human_ppm: Option<f64>,
}

pub fn parse(text: &str) -> anyhow::Result<BTreeMap<String, Entry>> {
    let mut m: BTreeMap<String, serde_json::Value> = serde_json::from_str(text)?;
    m.retain(|k, _| !k.starts_with('_'));
    m.into_iter().map(|(k, v)| Ok((k, serde_json::from_value(v)?))).collect()
}

/// Set the four abundance columns for each listed element. A missing file is not an error.
pub async fn import_file(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let mut n = 0;
    for (sym, e) in parse(&std::fs::read_to_string(path)?)? {
        n += sqlx::query("UPDATE elements SET crust_ppm = $1, ocean_mg_l = $2, solar_ppma = $3, human_ppm = $4 WHERE symbol = $5")
            .bind(e.crust_ppm)
            .bind(e.ocean_mg_l)
            .bind(e.solar_ppma)
            .bind(e.human_ppm)
            .bind(sym)
            .execute(pool)
            .await?
            .rows_affected() as usize;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_file_parses() {
        let m = super::parse(include_str!("../data/abundance.json")).unwrap();
        assert!(m["O"].crust_ppm.unwrap() > 400_000.0);
        assert!(m["H"].solar_ppma.unwrap() > 900_000.0);
    }
}
