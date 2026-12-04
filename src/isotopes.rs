//! Naturally occurring isotopes from NIST "Atomic Weights and Isotopic Compositions".
//! `fetch` downloads the table and writes `data/isotopes.csv` (committed); `import_file` loads it into the DB.

use serde::{Deserialize, Serialize};
use sqlx::AnyPool;
use std::path::Path;

pub const DEFAULT_FILE: &str = "data/isotopes.csv";
const URL: &str = "https://physics.nist.gov/cgi-bin/Compositions/stand_alone.pl?ele=&ascii=ascii2&isotype=some";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Isotope {
    pub atomic_number: i64,
    /// NIST symbol; differs from the element's for deuterium (D) and tritium (T)
    pub label: String,
    pub mass_number: i64,
    pub atomic_mass: f64,
    /// natural abundance as a fraction (0–1)
    pub abundance: f64,
}

/// "1.00782503223(9)" -> 1.00782503223; "0.999885(70)" -> 0.999885. Empty or unparsable -> None.
fn number(s: &str) -> Option<f64> {
    s.split('(').next()?.trim().parse().ok()
}

/// Parse the NIST ASCII listing, keeping only isotopes with a natural abundance.
pub fn parse_nist(text: &str) -> Vec<Isotope> {
    let mut out = Vec::new();
    let (mut z, mut label, mut a, mut mass, mut ab) = (None, None, None, None, None);
    let mut flush = |z: &mut Option<i64>, label: &mut Option<String>, a: &mut Option<i64>, mass: &mut Option<f64>, ab: &mut Option<f64>| {
        if let (Some(zz), Some(l), Some(aa), Some(m), Some(x)) = (z.take(), label.take(), a.take(), mass.take(), ab.take()) {
            if x > 0.0 {
                out.push(Isotope { atomic_number: zz, label: l, mass_number: aa, atomic_mass: m, abundance: x });
            }
        }
        *z = None;
        *label = None;
        *a = None;
        *mass = None;
        *ab = None;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&mut z, &mut label, &mut a, &mut mass, &mut ab);
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "Atomic Number" => z = v.parse().ok(),
            "Atomic Symbol" => label = Some(v.to_string()),
            "Mass Number" => a = v.parse().ok(),
            "Relative Atomic Mass" => mass = number(v),
            "Isotopic Composition" => ab = number(v),
            _ => {}
        }
    }
    flush(&mut z, &mut label, &mut a, &mut mass, &mut ab);
    out
}

/// Download from NIST and write the CSV. Returns the number of isotopes.
pub async fn fetch(path: &Path) -> anyhow::Result<usize> {
    let http = reqwest::Client::builder().user_agent("periodic-lab").timeout(std::time::Duration::from_secs(60)).build()?;
    let text = http.get(URL).send().await?.error_for_status()?.text().await?;
    let isotopes = parse_nist(&text);
    anyhow::ensure!(isotopes.len() > 200, "NIST returned only {} isotopes; format may have changed", isotopes.len());
    let mut w = csv::Writer::from_path(path)?;
    for i in &isotopes {
        w.serialize(i)?;
    }
    w.flush()?;
    Ok(isotopes.len())
}

/// Upsert the CSV into the database. A missing file is not an error (returns 0).
pub async fn import_file(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let mut n = 0;
    for rec in csv::Reader::from_path(path)?.deserialize::<Isotope>() {
        let i = rec?;
        sqlx::query(
            "INSERT INTO isotopes (atomic_number, mass_number, label, atomic_mass, abundance)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (atomic_number, mass_number) DO UPDATE
             SET label = excluded.label, atomic_mass = excluded.atomic_mass, abundance = excluded.abundance",
        )
        .bind(i.atomic_number)
        .bind(i.mass_number)
        .bind(i.label)
        .bind(i.atomic_mass)
        .bind(i.abundance)
        .execute(pool)
        .await?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Atomic Number = 1\nAtomic Symbol = H\nMass Number = 1\nRelative Atomic Mass = 1.00782503223(9)\nIsotopic Composition = 0.999885(70)\n\nAtomic Number = 1\nAtomic Symbol = T\nMass Number = 3\nRelative Atomic Mass = 3.0160492779(24)\nIsotopic Composition = \n\nAtomic Number = 1\nAtomic Symbol = D\nMass Number = 2\nRelative Atomic Mass = 2.01410177812(12)\nIsotopic Composition = 0.000115(70)\n";

    #[test]
    fn keeps_only_natural_isotopes() {
        let v = parse_nist(SAMPLE);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].label.as_str(), v[0].mass_number), ("H", 1));
        assert!((v[0].abundance - 0.999885).abs() < 1e-9);
        assert_eq!(v[1].label, "D");
    }
}
