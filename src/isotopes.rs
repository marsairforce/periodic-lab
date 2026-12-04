//! Naturally occurring isotopes from NIST "Atomic Weights and Isotopic Compositions".
//! `fetch` downloads the table and writes `data/isotopes.csv` (committed); `fetch_decay` fills in stability,
//! half-life and decay modes from PubChem's element pages; `import_file` loads the CSV into the DB.
//! The CSV is the curated layer: edit a row and set `locked` to true to keep `fetch_decay` from overwriting it.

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
    /// true = observationally stable; empty = unknown
    #[serde(default)]
    pub stable: Option<bool>,
    /// e.g. "1.248 Gyr", "12.32 yr"
    #[serde(default)]
    pub half_life: Option<String>,
    /// e.g. "β⁻ 89.28%; EC β⁺ 10.72%"
    #[serde(default)]
    pub decay: Option<String>,
    #[serde(default)]
    pub locked: bool,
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
                out.push(Isotope { atomic_number: zz, label: l, mass_number: aa, atomic_mass: m, abundance: x, stable: None, half_life: None, decay: None, locked: false });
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
    let mut n = 0;
    anyhow::ensure!(isotopes.len() > 200, "NIST returned only {} isotopes; format may have changed", isotopes.len());
    // keep decay details already on file (from fetch_decay or hand edits)
    let old = read_csv(path).unwrap_or_default();
    let mut w = csv::Writer::from_path(path)?;
    for mut i in isotopes {
        if let Some(o) = old.iter().find(|o| o.atomic_number == i.atomic_number && o.mass_number == i.mass_number) {
            (i.stable, i.half_life, i.decay, i.locked) = (o.stable, o.half_life.clone(), o.decay.clone(), o.locked);
        }
        w.serialize(&i)?;
        n += 1;
    }
    w.flush()?;
    Ok(n)
}

fn read_csv(path: &Path) -> anyhow::Result<Vec<Isotope>> {
    Ok(csv::Reader::from_path(path)?.deserialize::<Isotope>().collect::<Result<_, _>>()?)
}

// ---- PubChem half-life / decay -------------------------------------------------------------

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Decay {
    pub stable: Option<bool>,
    pub half_life: Option<String>,
    pub decay: Option<String>,
}

/// "1.248 Gy (0.003)" -> "1.248 Gyr"; "7.651 m (0.019)" -> "7.651 min"; "Not-specified" -> None.
fn clean_half_life(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let head = raw.split('(').next().unwrap_or(raw).trim();
    if head.is_empty() || head.starts_with("Not") || head == "Stable" {
        return None;
    }
    let (num, unit) = match head.rsplit_once(' ') {
        Some((n, u)) => (n, u),
        None => return Some(head.to_string()),
    };
    let unit = match unit {
        "m" => "min".to_string(),
        "us" => "µs".to_string(),
        u if u.ends_with('y') => format!("{u}r"), // y, ky, My, Gy ... -> yr, kyr, Myr, Gyr
        u => u.to_string(),
    };
    Some(format!("{num} {unit}"))
}

/// "ec β+=100; β+p=0.37 (15)" -> "EC β⁺ 100%; β⁺p 0.37%". Abundance entries ("IS=...") are dropped.
fn clean_decay(raw: &str) -> Option<String> {
    let parts: Vec<String> = raw
        .split(';')
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && !seg.starts_with("IS"))
        .map(|seg| {
            let (mode, pct) = match seg.find(['=', '≈']) {
                Some(i) => (seg[..i].trim(), Some(seg[i..].trim_start_matches(['=', '≈']).split('(').next().unwrap_or("").trim())),
                None => (seg, None),
            };
            let mode = mode
                .split_whitespace()
                .map(|w| if w == "ec" { "EC".to_string() } else { w.replace("β+", "β⁺").replace("β-", "β⁻") })
                .collect::<Vec<_>>()
                .join(" ");
            match pct {
                Some(p) if !p.is_empty() => format!("{mode} {p}%"),
                _ => mode,
            }
        })
        .collect();
    if parts.is_empty() { None } else { Some(parts.join("; ")) }
}

/// Parse a PubChem element record into {mass number -> decay info}. Metastable states (e.g. "40Km") are skipped.
pub fn parse_pubchem(record: &serde_json::Value, symbol: &str) -> std::collections::HashMap<i64, Decay> {
    fn sections<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a serde_json::Value>) {
        if let Some(a) = v.get("Section").and_then(|s| s.as_array()) {
            for s in a {
                out.push(s);
                sections(s, out);
            }
        }
    }
    let mut all = Vec::new();
    sections(&record["Record"], &mut all);
    let Some(sec) = all.iter().find(|s| s["TOCHeading"] == "Atomic Mass, Half Life, and Decay") else {
        return Default::default();
    };
    let column = |name: &str| -> Vec<String> {
        sec["Information"]
            .as_array()
            .and_then(|a| a.iter().find(|i| i["Name"] == name))
            .and_then(|i| i["Value"]["StringWithMarkup"].as_array())
            .map(|a| a.iter().map(|x| x["String"].as_str().unwrap_or("").to_string()).collect())
            .unwrap_or_default()
    };
    let (nuclide, half, decay) = (column("Nuclide"), column("Half Life and Uncertainty"), column("Decay Modes, Intensities and Uncertainties [%]"));
    let mut out = std::collections::HashMap::new();
    for (i, n) in nuclide.iter().enumerate() {
        let digits: String = n.chars().take_while(char::is_ascii_digit).collect();
        if n[digits.len()..] != *symbol {
            continue;
        }
        let Ok(a) = digits.parse::<i64>() else { continue };
        let h = half.get(i).map(String::as_str).unwrap_or("");
        out.insert(
            a,
            Decay {
                stable: if h == "Stable" { Some(true) } else if h.is_empty() || h.starts_with("Not") { None } else { Some(false) },
                half_life: clean_half_life(h),
                // observationally stable isotopes only have theoretical ("?") modes; leave those out
                decay: if h == "Stable" { None } else { decay.get(i).and_then(|d| clean_decay(d)) },
            },
        );
    }
    out
}

/// Fill stability / half-life / decay in the CSV from PubChem (one request per element). Skips `locked` rows.
pub async fn fetch_decay(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    let mut rows = read_csv(path)?;
    let http = reqwest::Client::builder().user_agent("periodic-lab").timeout(std::time::Duration::from_secs(60)).build()?;
    let mut zs: Vec<i64> = rows.iter().map(|r| r.atomic_number).collect();
    zs.dedup();
    let mut filled = 0;
    for (k, z) in zs.iter().enumerate() {
        let symbol: String = sqlx::query_scalar("SELECT symbol FROM elements WHERE atomic_number = $1").bind(*z).fetch_one(pool).await?;
        let url = format!("https://pubchem.ncbi.nlm.nih.gov/rest/pug_view/data/element/{z}/JSON");
        let mut body = None;
        for attempt in 0..4u64 {
            match http.get(&url).send().await.and_then(|r| r.error_for_status()) {
                Ok(r) => {
                    body = Some(r.json::<serde_json::Value>().await?);
                    break;
                }
                Err(e) if attempt < 3 => {
                    eprintln!("  {symbol}: {e}; retrying");
                    tokio::time::sleep(std::time::Duration::from_secs(3 * (attempt + 1))).await;
                }
                Err(e) => eprintln!("[{}/{}] {symbol}: FAILED: {e}", k + 1, zs.len()),
            }
        }
        if let Some(rec) = body {
            let info = parse_pubchem(&rec, &symbol);
            let mut n = 0;
            for r in rows.iter_mut().filter(|r| r.atomic_number == *z && !r.locked) {
                if let Some(d) = info.get(&r.mass_number) {
                    (r.stable, r.half_life, r.decay) = (d.stable, d.half_life.clone(), d.decay.clone());
                    n += 1;
                }
            }
            println!("[{}/{}] {symbol}: {n} isotopes", k + 1, zs.len());
            filled += n;
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    let mut w = csv::Writer::from_path(path)?;
    for r in &rows {
        w.serialize(r)?;
    }
    w.flush()?;
    Ok(filled)
}

/// Upsert the CSV into the database. A missing file is not an error (returns 0).
pub async fn import_file(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let mut n = 0;
    for i in read_csv(path)? {
        sqlx::query(
            "INSERT INTO isotopes (atomic_number, mass_number, label, atomic_mass, abundance, stable, half_life, decay)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (atomic_number, mass_number) DO UPDATE
             SET label = excluded.label, atomic_mass = excluded.atomic_mass, abundance = excluded.abundance,
                 stable = excluded.stable, half_life = excluded.half_life, decay = excluded.decay",
        )
        .bind(i.atomic_number)
        .bind(i.mass_number)
        .bind(i.label)
        .bind(i.atomic_mass)
        .bind(i.abundance)
        .bind(i.stable.map(i64::from))
        .bind(i.half_life)
        .bind(i.decay)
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
    fn cleans_pubchem_strings() {
        assert_eq!(clean_half_life("1.248 Gy (0.003)").as_deref(), Some("1.248 Gyr"));
        assert_eq!(clean_half_life("7.651 m (0.019)").as_deref(), Some("7.651 min"));
        assert_eq!(clean_half_life("21.95 us (0.11)").as_deref(), Some("21.95 µs"));
        assert_eq!(clean_half_life("Stable"), None);
        assert_eq!(clean_half_life("Not-specified (<25ns)"), None);
        assert_eq!(clean_decay("IS=0.0117 (1); β-=89.28 (13); ec β+=10.72 (13)").as_deref(), Some("β⁻ 89.28%; EC β⁺ 10.72%"));
        assert_eq!(clean_decay("IS=93.2581 (44)"), None);
    }

    #[test]
    fn parses_pubchem_record() {
        let col = |name: &str, v: &[&str]| serde_json::json!({"Name": name, "Value": {"StringWithMarkup": v.iter().map(|s| serde_json::json!({"String": s})).collect::<Vec<_>>()}});
        let rec = serde_json::json!({"Record": {"Section": [{"TOCHeading": "Isotopes", "Section": [{"TOCHeading": "Atomic Mass, Half Life, and Decay", "Information": [
            col("Nuclide", &["39K", "40K", "40Km"]),
            col("Half Life and Uncertainty", &["Stable", "1.248 Gy (0.003)", "336 ns (12)"]),
            col("Decay Modes, Intensities and Uncertainties [%]", &["IS=93.2581 (44)", "IS=0.0117 (1); β-=89.28 (13); ec β+=10.72 (13)", "IT=100"]),
        ]}]}]}});
        let m = parse_pubchem(&rec, "K");
        assert_eq!(m.len(), 2); // metastable 40Km skipped
        assert_eq!(m[&39].stable, Some(true));
        assert_eq!(m[&40].stable, Some(false));
        assert_eq!(m[&40].half_life.as_deref(), Some("1.248 Gyr"));
    }

    #[test]
    fn keeps_only_natural_isotopes() {
        let v = parse_nist(SAMPLE);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].label.as_str(), v[0].mass_number), ("H", 1));
        assert!((v[0].abundance - 0.999885).abs() < 1e-9);
        assert_eq!(v[1].label, "D");
    }
}
