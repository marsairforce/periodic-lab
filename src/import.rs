use serde::Deserialize;
use sqlx::AnyPool;
use std::io::Read;

const BUNDLED_CSV: &str = include_str!("../data/pubchem_periodic_table.csv");

/// One row of PubChem's periodic table CSV (https://pubchem.ncbi.nlm.nih.gov/rest/pug/periodictable/CSV).
/// Empty cells deserialize to `None`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    atomic_number: i64,
    symbol: String,
    name: String,
    atomic_weight: Option<f64>,
    #[serde(rename = "CPKHexColor")]
    cpk_hex_color: Option<String>,
    electron_configuration: Option<String>,
    electronegativity: Option<f64>,
    atomic_radius: Option<f64>,
    ionization_energy: Option<f64>,
    electron_affinity: Option<f64>,
    oxidation_states: Option<String>,
    standard_state: Option<String>,
    melting_point: Option<f64>,
    boiling_point: Option<f64>,
    density: Option<f64>,
    group_block: Option<String>,
    year_discovered: Option<String>,
}

/// PubChem's CSV has no period/group columns; derive them from Z (standard 18-column layout,
/// f-block elements get `group = None`).
pub fn layout(z: i64) -> (i64, Option<i64>, &'static str) {
    let period = match z {
        1..=2 => 1,
        3..=10 => 2,
        11..=18 => 3,
        19..=36 => 4,
        37..=54 => 5,
        55..=86 => 6,
        _ => 7,
    };
    let group = match z {
        1 => Some(1),
        2 => Some(18),
        3..=4 | 11..=12 => Some(z - if z < 11 { 2 } else { 10 }),
        5..=10 => Some(z + 8),
        13..=18 => Some(z), // 13..18
        19..=36 => Some(z - 18),
        37..=54 => Some(z - 36),
        55..=56 => Some(z - 54),
        57..=71 => None,
        72..=86 => Some(z - 68),
        87..=88 => Some(z - 86),
        89..=103 => None,
        _ => Some(z - 100),
    };
    let block = match group {
        None => "f",
        Some(1 | 2) | Some(18) if z == 2 => "s",
        Some(1 | 2) => "s",
        Some(3..=12) => "d",
        _ => "p",
    };
    (period, group, block)
}

pub async fn import_reader<R: Read>(pool: &AnyPool, reader: R) -> anyhow::Result<usize> {
    let mut rdr = csv::Reader::from_reader(reader);
    let mut tx = pool.begin().await?;
    let mut n = 0;
    for rec in rdr.deserialize::<Row>() {
        let r = rec?;
        let (period, group, block) = layout(r.atomic_number);
        sqlx::query(
            "INSERT INTO elements (atomic_number, symbol, name, atomic_mass, category, period, group_num, block,
                standard_state, electron_configuration, electronegativity, atomic_radius, ionization_energy,
                electron_affinity, oxidation_states, density, melting_point, boiling_point, year_discovered, cpk_hex)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)
             ON CONFLICT (atomic_number) DO UPDATE SET
                symbol=excluded.symbol, name=excluded.name, atomic_mass=excluded.atomic_mass,
                category=excluded.category, period=excluded.period, group_num=excluded.group_num,
                block=excluded.block, standard_state=excluded.standard_state,
                electron_configuration=excluded.electron_configuration,
                electronegativity=excluded.electronegativity, atomic_radius=excluded.atomic_radius,
                ionization_energy=excluded.ionization_energy, electron_affinity=excluded.electron_affinity,
                oxidation_states=excluded.oxidation_states, density=excluded.density,
                melting_point=excluded.melting_point, boiling_point=excluded.boiling_point,
                year_discovered=excluded.year_discovered, cpk_hex=excluded.cpk_hex",
        )
        .bind(r.atomic_number)
        .bind(r.symbol)
        .bind(r.name)
        .bind(r.atomic_weight)
        .bind(r.group_block)
        .bind(period)
        .bind(group)
        .bind(block)
        .bind(r.standard_state)
        .bind(r.electron_configuration)
        .bind(r.electronegativity)
        .bind(r.atomic_radius)
        .bind(r.ionization_energy)
        .bind(r.electron_affinity)
        .bind(r.oxidation_states)
        .bind(r.density)
        .bind(r.melting_point)
        .bind(r.boiling_point)
        .bind(r.year_discovered)
        .bind(r.cpk_hex_color)
        .execute(&mut *tx)
        .await?;
        n += 1;
    }
    tx.commit().await?;
    Ok(n)
}

/// Seed from the bundled CSV when the table is empty. Returns true if seeded.
pub async fn seed_if_empty(pool: &AnyPool) -> anyhow::Result<bool> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM elements").fetch_one(pool).await?;
    if count > 0 {
        return Ok(false);
    }
    import_reader(pool, BUNDLED_CSV.as_bytes()).await?;
    Ok(true)
}

/// Upsert every `<Symbol>_<label>.cif` in `dir` into `crystal_structures`. Missing dir is not an error.
pub async fn import_crystals(pool: &AnyPool, dir: &std::path::Path) -> anyhow::Result<usize> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(0) };
    let mut n = 0;
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cif") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let Some((symbol, label)) = stem.split_once('_') else { continue };
        sqlx::query(
            "INSERT INTO crystal_structures (symbol, label, cif, source) VALUES ($1,$2,$3,'generated')
             ON CONFLICT (symbol, label) DO UPDATE SET cif = excluded.cif, source = excluded.source",
        )
        .bind(symbol)
        .bind(label)
        .bind(std::fs::read_to_string(&path)?)
        .execute(pool)
        .await?;
        n += 1;
    }
    Ok(n)
}
