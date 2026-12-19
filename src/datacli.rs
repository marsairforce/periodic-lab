//! Unified seed / fetch / dump data lifecycle (see docs/seed-cli-design.md).
//!
//! Adopted lifecycle: the database is the working store; files are
//! import/export artifacts moved deliberately. Server boot seeds only on
//! first run (empty DB). After that, `seed` (CLI) / Reload (Settings) pulls
//! files into the DB, `dump`/`export` writes DB state back to files — either
//! as gitignored `*-user.csv` overlays or into the seed files — and
//! `apply-overlay` flattens overlays into the seed files for sharing.
//!
//! Overlay merge is a union filesystem for rows: seed file + optional
//! `-user.csv`, merged by stable key, user wins. Add -> user layer only;
//! edit a seed row -> full-row override in the user file (copy-on-write);
//! delete a seed row -> tombstone (`_deleted=1`); delete your own row ->
//! it leaves the user file.

use crate::{abundance, descriptions, glossary, import, isotopes, models, seed, sources, uses};
use anyhow::bail;
use serde::Serialize;
use sqlx::AnyPool;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const UNITS: [&str; 11] = [
    "elements", "descriptions", "isotopes", "molecules", "materials", "models", "uses",
    "abundance", "glossary", "crystals", "spectra",
];
pub const CURATED: [&str; 3] = ["molecules", "materials", "glossary"];

#[derive(Debug, Clone, Default)]
pub struct SeedOptions {
    pub only: Vec<String>,
    pub check: bool,
    pub prune: bool,
    pub data_dir: PathBuf,
}
impl SeedOptions {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir, ..Default::default() }
    }
    fn wants(&self, unit: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|u| u == unit)
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UnitReport {
    pub name: String,
    pub file_rows: usize,
    pub db_rows: usize,
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub would_prune: usize,
    pub pending: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollectionInfo {
    pub name: String,
    pub db_rows: usize,
    pub dirty: bool,
    pub last_export: Option<String>,
    pub last_reload: Option<String>,
    pub overlay_file: Option<String>,
    pub overlay_exists: bool,
}

fn hash_text(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}
fn now_stamp() -> String {
    // Seconds since epoch as text; display-only, avoids a chrono dependency.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}
fn unit_files(unit: &str, dir: &Path) -> Vec<PathBuf> {
    let f = |n: &str| dir.join(n);
    match unit {
        "elements" => vec![f("pubchem_periodic_table.csv")],
        "descriptions" => vec![f("element_descriptions.json")],
        "isotopes" => vec![f("isotopes.csv")],
        "molecules" => vec![f("molecules.txt"), f("molecules_snapshot.json"), f("molecules-user.csv")],
        "materials" => vec![f("materials.txt"), f("materials_snapshot.json"), f("materials-user.csv")],
        "models" => vec![dir.join("molecules_3d")],
        "uses" => vec![f("molecule_uses.json"), f("material_uses.json")],
        "abundance" => vec![f("abundance.json")],
        "glossary" => vec![f("glossary.json"), f("glossary-user.csv")],
        "crystals" => vec![dir.join("crystals")],
        "spectra" => vec![f("spectral_lines.csv")],
        _ => vec![],
    }
}
fn file_hash(unit: &str, dir: &Path) -> String {
    let mut acc = String::new();
    for p in unit_files(unit, dir) {
        if p.is_dir() {
            let mut names: Vec<_> = std::fs::read_dir(&p)
                .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned())).collect())
                .unwrap_or_default();
            names.sort();
            for n in names {
                acc.push_str(&n);
                if let Ok(t) = std::fs::read_to_string(p.join(&n)) {
                    acc.push_str(&t);
                }
            }
        } else if let Ok(t) = std::fs::read_to_string(&p) {
            acc.push_str(&p.to_string_lossy());
            acc.push_str(&t);
        }
    }
    hash_text(&acc)
}

async fn count(pool: &AnyPool, sql: &str) -> anyhow::Result<usize> {
    let n: i64 = sqlx::query_scalar(sql).fetch_one(pool).await?;
    Ok(n.max(0) as usize)
}
pub async fn db_rows(pool: &AnyPool, unit: &str) -> anyhow::Result<usize> {
    Ok(match unit {
        "elements" => count(pool, "SELECT COUNT(*) FROM elements").await?,
        "descriptions" => count(pool, "SELECT COUNT(*) FROM elements WHERE summary IS NOT NULL").await?,
        "isotopes" => count(pool, "SELECT COUNT(*) FROM isotopes").await?,
        "molecules" => count(pool, "SELECT COUNT(*) FROM molecules").await?,
        "materials" => count(pool, "SELECT COUNT(*) FROM materials").await?,
        "models" => count(pool, "SELECT COUNT(*) FROM molecules WHERE sdf_3d IS NOT NULL AND sdf_3d <> ''").await?,
        "uses" => count(pool, "SELECT (SELECT COUNT(*) FROM molecules WHERE uses IS NOT NULL)+(SELECT COUNT(*) FROM materials WHERE uses IS NOT NULL)").await?,
        "abundance" => count(pool, "SELECT COUNT(*) FROM elements WHERE crust_ppm IS NOT NULL OR ocean_mg_l IS NOT NULL OR solar_ppma IS NOT NULL OR human_ppm IS NOT NULL").await?,
        "glossary" => count(pool, "SELECT COUNT(*) FROM glossary").await?,
        "crystals" => count(pool, "SELECT COUNT(*) FROM crystal_structures").await?,
        "spectra" => count(pool, "SELECT COUNT(*) FROM spectral_lines").await?,
        _ => 0,
    })
}

/// Canonical text of a collection's DB state, for dirty detection.
async fn db_canonical(pool: &AnyPool, unit: &str) -> anyhow::Result<String> {
    let mut out = String::new();
    macro_rules! rows {
        ($sql:expr, $t:ty) => {{
            let rows: Vec<$t> = sqlx::query_as($sql).fetch_all(pool).await?;
            for r in rows {
                out.push_str(&format!("{r:?}\n"));
            }
        }};
    }
    match unit {
        "elements" => rows!("SELECT atomic_number,symbol,name,atomic_mass,category FROM elements ORDER BY atomic_number", (i64,String,String,Option<f64>,Option<String>)),
        "descriptions" => rows!("SELECT atomic_number,summary,image_url FROM elements ORDER BY atomic_number", (i64,Option<String>,Option<String>)),
        "isotopes" => rows!("SELECT atomic_number,mass_number,label,atomic_mass,abundance FROM isotopes ORDER BY 1,2", (i64,i64,String,f64,f64)),
        "molecules" => rows!("SELECT cid,name,formula,family,tags,uses,source FROM molecules ORDER BY LOWER(name),cid", (i64,String,String,Option<String>,Option<String>,Option<String>,Option<String>)),
        "materials" => rows!("SELECT id,name,formula,family,tags,uses,source FROM materials ORDER BY LOWER(name),id", (String,String,String,Option<String>,Option<String>,Option<String>,String)),
        "models" => rows!("SELECT cid,model_source,CAST(length(COALESCE(sdf_3d,'')) AS BIGINT) FROM molecules WHERE sdf_3d IS NOT NULL ORDER BY cid", (i64,Option<String>,i64)),
        "uses" => {
            rows!("SELECT name,uses FROM molecules ORDER BY LOWER(name)", (String,Option<String>));
            rows!("SELECT name,uses FROM materials ORDER BY LOWER(name)", (String,Option<String>));
        }
        "abundance" => rows!("SELECT symbol,crust_ppm,ocean_mg_l,solar_ppma,human_ppm FROM elements ORDER BY atomic_number", (String,Option<f64>,Option<f64>,Option<f64>,Option<f64>)),
        "glossary" => rows!("SELECT slug,term,category,definition,see_also FROM glossary ORDER BY slug", (String,String,String,String,String)),
        "crystals" => rows!("SELECT symbol,label,source,space_group,CAST(length(cif) AS BIGINT) FROM crystal_structures ORDER BY 1,2", (String,String,Option<String>,Option<String>,i64)),
        "spectra" => rows!("SELECT symbol,wavelength_nm,intensity FROM spectral_lines ORDER BY 1,2", (String,f64,f64)),
        _ => {}
    }
    Ok(out)
}

async fn set_baseline(pool: &AnyPool, unit: &str, dir: &Path, export: bool, reload: bool) -> anyhow::Result<()> {
    let h = hash_text(&db_canonical(pool, unit).await?);
    let fh = file_hash(unit, dir);
    let now = now_stamp();
    sqlx::query(
        "INSERT INTO collection_state (name,baseline_hash,file_hash,last_export,last_reload) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (name) DO UPDATE SET baseline_hash=excluded.baseline_hash, file_hash=excluded.file_hash,
           last_export=COALESCE(excluded.last_export, collection_state.last_export),
           last_reload=COALESCE(excluded.last_reload, collection_state.last_reload)",
    )
    .bind(unit).bind(h).bind(fh)
    .bind(export.then(|| now.clone())).bind(reload.then_some(now))
    .execute(pool).await?;
    Ok(())
}

pub async fn collections(pool: &AnyPool, dir: &Path) -> anyhow::Result<Vec<CollectionInfo>> {
    let mut out = Vec::new();
    for unit in UNITS {
        let state: Option<(Option<String>, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT baseline_hash,last_export,last_reload FROM collection_state WHERE name=$1")
                .bind(unit).fetch_optional(pool).await?;
        let (baseline, last_export, last_reload) = state.unwrap_or((None, None, None));
        let current = hash_text(&db_canonical(pool, unit).await?);
        let overlay = CURATED.contains(&unit).then(|| format!("{unit}-user.csv"));
        let overlay_exists = overlay.as_ref().is_some_and(|f| dir.join(f).exists());
        out.push(CollectionInfo {
            name: unit.into(), db_rows: db_rows(pool, unit).await?,
            dirty: baseline.as_deref() != Some(current.as_str()),
            last_export, last_reload, overlay_file: overlay, overlay_exists,
        });
    }
    Ok(out)
}

// ---------- overlay CSV ----------
pub type OverlayRow = BTreeMap<String, String>;
pub fn read_overlay(path: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    if !path.exists() { return Ok(vec![]); }
    let mut rdr = csv::ReaderBuilder::new().comment(Some(b'#')).flexible(true).from_path(path)?;
    let headers = rdr.headers()?.clone();
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        let mut row = OverlayRow::new();
        for (h, v) in headers.iter().zip(rec.iter()) {
            row.insert(h.trim().to_string(), v.trim().to_string());
        }
        if row.values().any(|v| !v.is_empty()) { out.push(row); }
    }
    Ok(out)
}
pub fn write_overlay(path: &Path, headers: &[&str], rows: &[OverlayRow]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let mut wtr = csv::Writer::from_path(path)?;
    wtr.write_record(headers)?;
    for r in rows {
        wtr.write_record(headers.iter().map(|h| r.get(*h).map(String::as_str).unwrap_or("")))?;
    }
    wtr.flush()?;
    Ok(())
}
fn deleted(r: &OverlayRow) -> bool {
    matches!(r.get("_deleted").map(String::as_str), Some("1") | Some("true") | Some("yes"))
}
fn opt(s: Option<&String>) -> Option<String> {
    s.filter(|v| !v.trim().is_empty()).cloned()
}

/// Merge seed entries with overlay rows by key: user wins, tombstones remove.
/// Pure function — the heart of the overlay model, unit-tested below.
pub fn merge_overlay(
    seed: Vec<OverlayRow>, overlay: Vec<OverlayRow>, key: &str,
) -> Vec<OverlayRow> {
    let mut map: BTreeMap<String, OverlayRow> = BTreeMap::new();
    for r in seed {
        if let Some(k) = r.get(key) { map.insert(k.to_lowercase(), r); }
    }
    for r in overlay {
        let Some(k) = r.get(key).map(|k| k.to_lowercase()) else { continue };
        if deleted(&r) { map.remove(&k); } else { map.insert(k, r); }
    }
    map.into_values().collect()
}

fn molecule_seed_rows(dir: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    let path = dir.join("molecules.txt");
    if !path.exists() { return Ok(vec![]); }
    let uses_map = uses::parse(&std::fs::read_to_string(dir.join("molecule_uses.json")).unwrap_or_else(|_| "{}".into()))?;
    let snap: BTreeMap<String, String> = {
        let p = dir.join("molecules_snapshot.json");
        if p.exists() {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p)?)?;
            v["molecules"].as_array().map(|a| a.iter().filter_map(|m| {
                Some((m["name"].as_str()?.to_lowercase(), m["formula"].as_str()?.to_string()))
            }).collect()).unwrap_or_default()
        } else { BTreeMap::new() }
    };
    Ok(std::fs::read_to_string(path)?.lines().filter_map(sources::parse_seed_line).map(|e| {
        let mut r = OverlayRow::new();
        r.insert("name".into(), e.query.clone());
        r.insert("family".into(), e.family.unwrap_or_default());
        r.insert("tags".into(), e.tags.unwrap_or_default());
        r.insert("formula".into(), snap.get(&e.query.to_lowercase()).cloned().unwrap_or_default());
        r.insert("uses".into(), uses_map.get(&e.query).cloned().unwrap_or_default());
        r.insert("_deleted".into(), "0".into());
        r
    }).collect())
}
fn material_seed_rows(dir: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    let path = dir.join("materials.txt");
    if !path.exists() { return Ok(vec![]); }
    let uses_map = uses::parse(&std::fs::read_to_string(dir.join("material_uses.json")).unwrap_or_else(|_| "{}".into()))?;
    let mut out: Vec<OverlayRow> = Vec::new();
    for m in std::fs::read_to_string(path)?.lines().filter_map(sources::parse_material_line) {
        let name = m.name.clone().unwrap_or_else(|| m.formula.clone());
        // duplicate lines (MgO, NiO, ...) merge with unioned tags, as seed does
        if let Some(prev) = out.iter_mut().find(|r| r["name"].eq_ignore_ascii_case(&name)) {
            let mut tags: Vec<String> = prev["tags"].split(',').filter(|t| !t.is_empty()).map(String::from).collect();
            for t in m.tags.as_deref().unwrap_or("").split(',').filter(|t| !t.is_empty()) {
                if !tags.iter().any(|x| x == t) { tags.push(t.to_string()); }
            }
            prev.insert("tags".into(), tags.join(","));
            continue;
        }
        let mut r = OverlayRow::new();
        r.insert("name".into(), name.clone());
        r.insert("formula".into(), m.formula);
        r.insert("family".into(), m.family.unwrap_or_default());
        r.insert("tags".into(), m.tags.unwrap_or_default());
        r.insert("uses".into(), uses_map.get(&name).cloned().unwrap_or_default());
        r.insert("_deleted".into(), "0".into());
        out.push(r);
    }
    Ok(out)
}
fn glossary_seed_rows(dir: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    let path = dir.join("glossary.json");
    if !path.exists() { return Ok(vec![]); }
    let v: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    Ok(v.iter().map(|e| {
        let term = e["term"].as_str().unwrap_or_default().to_string();
        let mut r = OverlayRow::new();
        r.insert("slug".into(), glossary::slugify(&term));
        r.insert("term".into(), term);
        r.insert("category".into(), e["category"].as_str().unwrap_or_default().into());
        r.insert("definition".into(), e["definition"].as_str().unwrap_or_default().into());
        r.insert("see_also".into(), e["see_also"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default());
        r.insert("_deleted".into(), "0".into());
        r
    }).collect())
}
pub fn curated_seed_rows(unit: &str, dir: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    match unit {
        "molecules" => molecule_seed_rows(dir),
        "materials" => material_seed_rows(dir),
        "glossary" => glossary_seed_rows(dir),
        _ => Ok(vec![]),
    }
}
fn curated_key(unit: &str) -> &'static str { if unit == "glossary" { "slug" } else { "name" } }
fn curated_headers(unit: &str) -> &'static [&'static str] {
    match unit {
        "molecules" => &["name", "family", "tags", "formula", "uses", "_deleted"],
        "materials" => &["name", "formula", "family", "tags", "uses", "_deleted"],
        _ => &["slug", "term", "category", "definition", "see_also", "_deleted"],
    }
}
pub fn merged_curated(unit: &str, dir: &Path) -> anyhow::Result<Vec<OverlayRow>> {
    let overlay = read_overlay(&dir.join(format!("{unit}-user.csv")))?;
    Ok(merge_overlay(curated_seed_rows(unit, dir)?, overlay, curated_key(unit)))
}

async fn db_curated_rows(pool: &AnyPool, unit: &str) -> anyhow::Result<Vec<OverlayRow>> {
    let mut out = Vec::new();
    match unit {
        "molecules" => {
            let rows: Vec<(String,String,Option<String>,Option<String>,Option<String>)> =
                sqlx::query_as("SELECT name,formula,family,tags,uses FROM molecules ORDER BY LOWER(name)").fetch_all(pool).await?;
            for (name, formula, family, tags, uses_) in rows {
                out.push(BTreeMap::from([("name".into(),name),("formula".into(),formula),
                    ("family".into(),family.unwrap_or_default()),("tags".into(),tags.unwrap_or_default()),
                    ("uses".into(),uses_.unwrap_or_default()),("_deleted".into(),"0".into())]));
            }
        }
        "materials" => {
            let rows: Vec<(String,String,Option<String>,Option<String>,Option<String>)> =
                sqlx::query_as("SELECT name,formula,family,tags,uses FROM materials ORDER BY LOWER(name)").fetch_all(pool).await?;
            for (name, formula, family, tags, uses_) in rows {
                out.push(BTreeMap::from([("name".into(),name),("formula".into(),formula),
                    ("family".into(),family.unwrap_or_default()),("tags".into(),tags.unwrap_or_default()),
                    ("uses".into(),uses_.unwrap_or_default()),("_deleted".into(),"0".into())]));
            }
        }
        "glossary" => {
            let rows: Vec<(String,String,String,String,String)> =
                sqlx::query_as("SELECT slug,term,category,definition,see_also FROM glossary ORDER BY slug").fetch_all(pool).await?;
            for (slug, term, category, definition, see_also) in rows {
                out.push(BTreeMap::from([("slug".into(),slug),("term".into(),term),("category".into(),category),
                    ("definition".into(),definition),("see_also".into(),see_also),("_deleted".into(),"0".into())]));
            }
        }
        _ => {}
    }
    Ok(out)
}

/// Diff merged file state vs DB for a curated collection.
fn diff_curated(file: &[OverlayRow], db: &[OverlayRow], key: &str) -> (usize, usize, usize, usize) {
    let fm: BTreeMap<String, &OverlayRow> = file.iter().filter_map(|r| r.get(key).map(|k| (k.to_lowercase(), r))).collect();
    let dm: BTreeMap<String, &OverlayRow> = db.iter().filter_map(|r| r.get(key).map(|k| (k.to_lowercase(), r))).collect();
    let (mut ins, mut upd, mut same) = (0, 0, 0);
    for (k, fr) in &fm {
        match dm.get(k) {
            None => ins += 1,
            Some(dr) => {
                // compare shared non-key fields present in file row
                let differs = fr.iter().any(|(f, v)| f != "_deleted" && dr.get(f).map(String::as_str).unwrap_or("") != v.as_str()
                    && !(v.is_empty() && dr.get(f).is_none_or(|x| x.is_empty())));
                if differs { upd += 1 } else { same += 1 }
            }
        }
    }
    let prune = dm.keys().filter(|k| !fm.contains_key(*k)).count();
    (ins, upd, same, prune)
}

async fn apply_overlay(pool: &AnyPool, unit: &str, dir: &Path) -> anyhow::Result<usize> {
    let rows = read_overlay(&dir.join(format!("{unit}-user.csv")))?;
    let mut n = 0;
    for r in &rows {
        match unit {
            "molecules" => {
                let name = r.get("name").cloned().unwrap_or_default();
                if deleted(r) {
                    n += sqlx::query("DELETE FROM molecules WHERE LOWER(name)=LOWER($1)").bind(&name).execute(pool).await?.rows_affected() as usize;
                } else {
                    let done = sqlx::query("UPDATE molecules SET family=$1,tags=$2,uses=$3,formula=CASE WHEN $4='' THEN formula ELSE $4 END WHERE LOWER(name)=LOWER($5)")
                        .bind(opt(r.get("family"))).bind(opt(r.get("tags"))).bind(opt(r.get("uses")))
                        .bind(r.get("formula").cloned().unwrap_or_default()).bind(&name).execute(pool).await?.rows_affected();
                    if done == 0 {
                        // user-added row: stable negative CID via seed hash path (name-only, source=user)
                        let cid = seed::user_cid(&name);
                        sqlx::query("INSERT INTO molecules (cid,name,formula,smiles,family,tags,uses,source) VALUES ($1,$2,$3,'',$4,$5,$6,'user') ON CONFLICT (cid) DO NOTHING")
                            .bind(cid).bind(&name).bind(r.get("formula").cloned().unwrap_or_default())
                            .bind(opt(r.get("family"))).bind(opt(r.get("tags"))).bind(opt(r.get("uses")))
                            .execute(pool).await?;
                    }
                    n += 1;
                }
            }
            "materials" => {
                let name = r.get("name").cloned().unwrap_or_default();
                if deleted(r) {
                    n += sqlx::query("DELETE FROM materials WHERE LOWER(name)=LOWER($1)").bind(&name).execute(pool).await?.rows_affected() as usize;
                } else {
                    let done = sqlx::query("UPDATE materials SET formula=$1,family=$2,tags=$3,uses=$4 WHERE LOWER(name)=LOWER($5)")
                        .bind(r.get("formula").cloned().unwrap_or_default()).bind(opt(r.get("family")))
                        .bind(opt(r.get("tags"))).bind(opt(r.get("uses"))).bind(&name).execute(pool).await?.rows_affected();
                    if done == 0 {
                        let id = format!("user:{}", glossary::slugify(&name));
                        sqlx::query("INSERT INTO materials (id,name,formula,family,tags,uses,source,cif) VALUES ($1,$2,$3,$4,$5,$6,'user','') ON CONFLICT (id) DO NOTHING")
                            .bind(id).bind(&name).bind(r.get("formula").cloned().unwrap_or_default())
                            .bind(opt(r.get("family"))).bind(opt(r.get("tags"))).bind(opt(r.get("uses")))
                            .execute(pool).await?;
                    }
                    n += 1;
                }
            }
            "glossary" => {
                let slug = r.get("slug").cloned().unwrap_or_else(|| glossary::slugify(r.get("term").map(String::as_str).unwrap_or("")));
                if deleted(r) {
                    n += sqlx::query("DELETE FROM glossary WHERE slug=$1").bind(&slug).execute(pool).await?.rows_affected() as usize;
                } else {
                    sqlx::query("INSERT INTO glossary (slug,term,category,definition,see_also) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (slug) DO UPDATE SET term=excluded.term,category=excluded.category,definition=excluded.definition,see_also=excluded.see_also")
                        .bind(&slug).bind(r.get("term").cloned().unwrap_or_default())
                        .bind(r.get("category").cloned().unwrap_or_default())
                        .bind(r.get("definition").cloned().unwrap_or_default())
                        .bind(r.get("see_also").cloned().unwrap_or_default())
                        .execute(pool).await?;
                    n += 1;
                }
            }
            _ => {}
        }
    }
    Ok(n)
}

// ---------- seed ----------
async fn seed_spectra(pool: &AnyPool, dir: &Path) -> anyhow::Result<usize> {
    let path = dir.join("spectral_lines.csv");
    if !path.exists() { return Ok(0); }
    let mut rdr = csv::Reader::from_path(&path)?;
    let mut by_sym: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for rec in rdr.records() {
        let rec = rec?;
        if rec.len() < 3 { continue; }
        by_sym.entry(rec[0].trim().to_string()).or_default()
            .push((rec[1].trim().parse()?, rec[2].trim().parse()?));
    }
    let mut n = 0;
    for (sym, lines) in by_sym {
        sqlx::query("DELETE FROM spectral_lines WHERE symbol=$1").bind(&sym).execute(pool).await?;
        for (wl, inten) in lines {
            sqlx::query("INSERT INTO spectral_lines (symbol,wavelength_nm,intensity) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
                .bind(&sym).bind(wl).bind(inten).execute(pool).await?;
            n += 1;
        }
    }
    Ok(n)
}
async fn seed_crystals(pool: &AnyPool, dir: &Path) -> anyhow::Result<usize> {
    import::import_crystals(pool, &dir.join("crystals")).await?;
    let mut n = 0;
    // index.csv (symbol,label,source,space_group,file) for fetched structures
    let index = dir.join("crystals/index.csv");
    if index.exists() {
        for r in read_overlay(&index)? {
            let file = r.get("file").cloned().unwrap_or_default();
            let cif = std::fs::read_to_string(dir.join("crystals").join(&file)).unwrap_or_default();
            if cif.is_empty() { continue; }
            sqlx::query("INSERT INTO crystal_structures (symbol,label,cif,source,space_group) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (symbol,label) DO UPDATE SET cif=excluded.cif,source=excluded.source,space_group=excluded.space_group")
                .bind(r.get("symbol").cloned().unwrap_or_default()).bind(r.get("label").cloned().unwrap_or_default())
                .bind(cif).bind(opt(r.get("source"))).bind(opt(r.get("space_group"))).execute(pool).await?;
            n += 1;
        }
    }
    // dir import + index may describe the same structures; report DB truth
    let _ = n;
    db_rows(pool, "crystals").await
}
async fn seed_materials_snapshot(pool: &AnyPool, dir: &Path) -> anyhow::Result<usize> {
    let path = dir.join("materials_snapshot.json");
    if !path.exists() { return Ok(0); }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let mut n = 0;
    for m in v["materials"].as_array().cloned().unwrap_or_default() {
        let id = m["id"].as_str().unwrap_or_default();
        if id.is_empty() || id.starts_with("seed:") { continue; }
        let cif_file = m["cif_file"].as_str().unwrap_or_default();
        let cif = if cif_file.is_empty() { m["cif"].as_str().unwrap_or_default().to_string() }
            else { std::fs::read_to_string(dir.join(cif_file)).unwrap_or_default() };
        sqlx::query("INSERT INTO materials (id,name,formula,family,tags,crystal_system,space_group,space_group_number,nsites,density,band_gap,energy_above_hull,magnetic_ordering,total_magnetization,source,cif,uses)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
            ON CONFLICT (id) DO UPDATE SET name=excluded.name,formula=excluded.formula,crystal_system=excluded.crystal_system,space_group=excluded.space_group,space_group_number=excluded.space_group_number,nsites=excluded.nsites,density=excluded.density,band_gap=excluded.band_gap,energy_above_hull=excluded.energy_above_hull,magnetic_ordering=excluded.magnetic_ordering,total_magnetization=excluded.total_magnetization,source=excluded.source,cif=excluded.cif")
            .bind(id).bind(m["name"].as_str().unwrap_or_default()).bind(m["formula"].as_str().unwrap_or_default())
            .bind(m["family"].as_str()).bind(m["tags"].as_str()).bind(m["crystal_system"].as_str())
            .bind(m["space_group"].as_str()).bind(m["space_group_number"].as_i64()).bind(m["nsites"].as_i64())
            .bind(m["density"].as_f64()).bind(m["band_gap"].as_f64()).bind(m["energy_above_hull"].as_f64())
            .bind(m["magnetic_ordering"].as_str()).bind(m["total_magnetization"].as_f64())
            .bind(m["source"].as_str().unwrap_or("Materials Project")).bind(cif).bind(m["uses"].as_str())
            .execute(pool).await?;
        // absorb seed row for same name
        seed::absorb_material_seed(pool, id, m["name"].as_str().unwrap_or_default()).await?;
        n += 1;
    }
    Ok(n)
}

async fn prune_curated(pool: &AnyPool, unit: &str, dir: &Path) -> anyhow::Result<usize> {
    let merged = merged_curated(unit, dir)?;
    let key = curated_key(unit);
    let keep: BTreeSet<String> = merged.iter().filter_map(|r| r.get(key).map(|k| k.to_lowercase())).collect();
    let db = db_curated_rows(pool, unit).await?;
    let mut n = 0;
    for r in db {
        let k = r.get(key).cloned().unwrap_or_default();
        if keep.contains(&k.to_lowercase()) { continue; }
        // only prune seed-owned rows; enriched/user rows are never pruned
        n += match unit {
            "molecules" => sqlx::query("DELETE FROM molecules WHERE LOWER(name)=LOWER($1) AND source IN ('seed','snapshot')").bind(&k).execute(pool).await?.rows_affected() as usize,
            "materials" => sqlx::query("DELETE FROM materials WHERE LOWER(name)=LOWER($1) AND source='seed'").bind(&k).execute(pool).await?.rows_affected() as usize,
            "glossary" => sqlx::query("DELETE FROM glossary WHERE slug=$1").bind(&k).execute(pool).await?.rows_affected() as usize,
            _ => 0,
        };
    }
    Ok(n)
}

/// Run seed (files -> DB) for selected units. With `check`, writes nothing and
/// reports the diff that a reload would apply.
pub async fn seed_run(pool: &AnyPool, opts: &SeedOptions) -> anyhow::Result<Vec<UnitReport>> {
    for u in &opts.only {
        if !UNITS.contains(&u.as_str()) { bail!("unknown seed unit '{u}' (units: {})", UNITS.join(", ")); }
    }
    let dir = &opts.data_dir;
    let mut reports = Vec::new();
    for unit in UNITS {
        if !opts.wants(unit) { continue; }
        let before = db_rows(pool, unit).await?;
        let mut rep = UnitReport { name: unit.into(), db_rows: before, ..Default::default() };
        if CURATED.contains(&unit) {
            let merged = merged_curated(unit, dir)?;
            rep.file_rows = merged.len();
            let db = db_curated_rows(pool, unit).await?;
            let (ins, upd, same, prune) = diff_curated(&merged, &db, curated_key(unit));
            rep.inserted = ins; rep.updated = upd; rep.unchanged = same; rep.would_prune = prune;
            rep.pending = ins + upd > 0 || (opts.prune && prune > 0);
        } else {
            // file-hash drift vs last seed/export is the pending signal for
            // units without a curated row diff.
            let stored: Option<(Option<String>,)> = sqlx::query_as("SELECT file_hash FROM collection_state WHERE name=$1")
                .bind(unit).fetch_optional(pool).await?;
            let fh = file_hash(unit, dir);
            rep.pending = stored.and_then(|s| s.0).as_deref() != Some(fh.as_str());
            rep.file_rows = before;
        }
        if opts.check {
            reports.push(rep);
            continue;
        }
        let loaded = match unit {
            "elements" => {
                let p = dir.join("pubchem_periodic_table.csv");
                if p.exists() { import::import_reader(pool, std::fs::File::open(p)?).await? }
                else if import::seed_if_empty(pool).await? { 118 } else { 0 }
            }
            "descriptions" => descriptions::import_file(pool, &dir.join("element_descriptions.json")).await?,
            "isotopes" => isotopes::import_file(pool, &dir.join("isotopes.csv")).await?,
            "molecules" => {
                let n = seed::seed_molecules(pool, &dir.join("molecules.txt"), &dir.join("molecules_snapshot.json")).await?;
                n + apply_overlay(pool, unit, dir).await?
            }
            "materials" => {
                let n = seed::seed_materials(pool, &dir.join("materials.txt")).await?;
                n + seed_materials_snapshot(pool, dir).await? + apply_overlay(pool, unit, dir).await?
            }
            "models" => models::import_dir(pool, &dir.join("molecules_3d")).await?,
            "uses" => {
                let (a, _) = uses::import_file(pool, "molecules", &dir.join("molecule_uses.json")).await?;
                let (b, _) = uses::import_file(pool, "materials", &dir.join("material_uses.json")).await?;
                // overlay uses win over the uses files
                a + b + apply_overlay(pool, "molecules", dir).await? + apply_overlay(pool, "materials", dir).await?
            }
            "abundance" => abundance::import_file(pool, &dir.join("abundance.json")).await?,
            "glossary" => glossary::import_file(pool, &dir.join("glossary.json")).await? + apply_overlay(pool, unit, dir).await?,
            "crystals" => seed_crystals(pool, dir).await?,
            "spectra" => seed_spectra(pool, dir).await?,
            _ => 0,
        };
        if opts.prune && CURATED.contains(&unit) {
            let p = prune_curated(pool, unit, dir).await?;
            rep.notes.push(format!("pruned {p} seed-owned rows"));
        }
        rep.db_rows = db_rows(pool, unit).await?;
        if !CURATED.contains(&unit) { rep.file_rows = loaded; }
        rep.pending = false;
        set_baseline(pool, unit, dir, false, true).await?;
        reports.push(rep);
    }
    // Later units (uses/models) write columns on earlier collections, so
    // refresh every baseline once the whole run has settled.
    if !opts.check {
        for rep in &reports {
            set_baseline(pool, &rep.name, dir, false, true).await?;
        }
    }
    Ok(reports)
}

pub async fn is_empty_db(pool: &AnyPool) -> anyhow::Result<bool> {
    Ok(count(pool, "SELECT COUNT(*) FROM elements").await? == 0)
}
/// First-run bootstrap only. Returns true if it seeded.
pub async fn seed_if_first_run(pool: &AnyPool, dir: &Path) -> anyhow::Result<bool> {
    if !is_empty_db(pool).await? { return Ok(false); }
    seed_run(pool, &SeedOptions::new(dir.to_path_buf())).await?;
    Ok(true)
}
/// Destructive reset: wipe reference tables, reseed from files (+overlay).
pub async fn reset(pool: &AnyPool, dir: &Path) -> anyhow::Result<Vec<UnitReport>> {
    for t in ["spectral_lines", "crystal_structures", "glossary", "isotopes", "materials", "molecules", "elements"] {
        sqlx::query(&format!("DELETE FROM {t}")).execute(pool).await?;
    }
    seed_run(pool, &SeedOptions::new(dir.to_path_buf())).await
}

// ---------- export / dump ----------
fn overlay_export_rows(seed_rows: &[OverlayRow], db_rows: &[OverlayRow], key: &str) -> Vec<OverlayRow> {
    let seed_map: BTreeMap<String, &OverlayRow> = seed_rows.iter().filter_map(|r| r.get(key).map(|k| (k.to_lowercase(), r))).collect();
    let db_keys: BTreeSet<String> = db_rows.iter().filter_map(|r| r.get(key).map(|k| k.to_lowercase())).collect();
    let mut out = Vec::new();
    for dr in db_rows {
        let k = dr.get(key).map(|k| k.to_lowercase()).unwrap_or_default();
        match seed_map.get(&k) {
            None => out.push(dr.clone()), // user-added
            Some(sr) => {
                let differs = dr.iter().any(|(f, v)| f != "_deleted" && sr.get(f).map(String::as_str).unwrap_or("") != v.as_str());
                if differs { out.push(dr.clone()); } // copy-on-write override
            }
        }
    }
    for sr in seed_rows {
        let k = sr.get(key).map(|k| k.to_lowercase()).unwrap_or_default();
        if !db_keys.contains(&k) {
            let mut tomb = OverlayRow::new();
            tomb.insert(key.into(), sr.get(key).cloned().unwrap_or_default());
            if key == "name" { tomb.insert("name".into(), sr.get("name").cloned().unwrap_or_default()); }
            tomb.insert("_deleted".into(), "1".into());
            out.push(tomb);
        }
    }
    out.sort_by(|a, b| a.get(key).cmp(&b.get(key)));
    out
}

fn write_seed_curated(unit: &str, rows: &[OverlayRow], dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    match unit {
        "molecules" => {
            let mut s = String::from("# Seed list for molecules. Format: <name> | <family> | <tag, tag, ...>\n# Exported by `periodic-lab dump --seed`; hand edits welcome, then Reload seed data.\n\n");
            for r in rows {
                s.push_str(&r.get("name").cloned().unwrap_or_default());
                let fam = r.get("family").cloned().unwrap_or_default();
                let tags = r.get("tags").cloned().unwrap_or_default();
                if !fam.is_empty() || !tags.is_empty() { s.push_str(&format!(" | {fam}")); }
                if !tags.is_empty() { s.push_str(&format!(" | {tags}")); }
                s.push('\n');
            }
            std::fs::write(dir.join("molecules.txt"), s)?;
        }
        "materials" => {
            let mut s = String::from("# Seed list for materials. Format: <formula> | <display name> | <family> | <tag, tag>\n# Exported by `periodic-lab dump --seed`; hand edits welcome, then Reload seed data.\n\n");
            for r in rows {
                s.push_str(&format!("{} | {}", r.get("formula").cloned().unwrap_or_default(), r.get("name").cloned().unwrap_or_default()));
                let fam = r.get("family").cloned().unwrap_or_default();
                let tags = r.get("tags").cloned().unwrap_or_default();
                if !fam.is_empty() || !tags.is_empty() { s.push_str(&format!(" | {fam}")); }
                if !tags.is_empty() { s.push_str(&format!(" | {tags}")); }
                s.push('\n');
            }
            std::fs::write(dir.join("materials.txt"), s)?;
        }
        "glossary" => {
            let arr: Vec<serde_json::Value> = rows.iter().map(|r| serde_json::json!({
                "term": r.get("term").cloned().unwrap_or_default(),
                "category": r.get("category").cloned().unwrap_or_default(),
                "definition": r.get("definition").cloned().unwrap_or_default(),
                "see_also": r.get("see_also").map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>()).unwrap_or_default(),
            })).collect();
            std::fs::write(dir.join("glossary.json"), serde_json::to_string_pretty(&arr)? + "\n")?;
        }
        _ => {}
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExportMode { Overlay, Seed }

/// Export DB state to files. Overlay: only the user layer for curated
/// collections. Seed: curated seed files + generated snapshot/index files
/// for the other units that have a file representation.
pub async fn export(pool: &AnyPool, dir: &Path, only: &[String], mode: ExportMode) -> anyhow::Result<Vec<String>> {
    let mut written = Vec::new();
    std::fs::create_dir_all(dir)?;
    for unit in UNITS {
        if !only.is_empty() && !only.iter().any(|u| u == unit) { continue; }
        match (unit, mode) {
            (u, ExportMode::Overlay) if CURATED.contains(&u) => {
                let rows = overlay_export_rows(&curated_seed_rows(u, dir)?, &db_curated_rows(pool, u).await?, curated_key(u));
                let path = dir.join(format!("{u}-user.csv"));
                write_overlay(&path, curated_headers(u), &rows)?;
                written.push(format!("{} ({} overlay rows)", path.display(), rows.len()));
            }
            (u, ExportMode::Seed) if CURATED.contains(&u) => {
                let rows = db_curated_rows(pool, u).await?;
                write_seed_curated(u, &rows, dir)?;
                written.push(format!("{u} seed file ({} rows)", rows.len()));
                // uses files follow the curated export
                if u == "molecules" || u == "materials" {
                    let map: BTreeMap<String, String> = rows.iter()
                        .filter_map(|r| Some((r.get("name")?.clone(), r.get("uses").filter(|u| !u.is_empty())?.clone()))).collect();
                    let file = if u == "molecules" { "molecule_uses.json" } else { "material_uses.json" };
                    std::fs::write(dir.join(file), serde_json::to_string_pretty(&map)? + "\n")?;
                    written.push(file.into());
                }
            }
            ("spectra", ExportMode::Seed) => {
                let rows: Vec<(String, f64, f64)> = sqlx::query_as("SELECT symbol,wavelength_nm,intensity FROM spectral_lines ORDER BY symbol,wavelength_nm").fetch_all(pool).await?;
                let mut wtr = csv::Writer::from_path(dir.join("spectral_lines.csv"))?;
                wtr.write_record(["symbol", "wavelength_nm", "intensity"])?;
                for (s, w, i) in &rows { wtr.write_record([s, &w.to_string(), &i.to_string()])?; }
                wtr.flush()?;
                written.push(format!("spectral_lines.csv ({} rows)", rows.len()));
            }
            ("isotopes", ExportMode::Seed) => {
                let rows: Vec<(i64,String,i64,f64,f64,Option<i64>,Option<String>,Option<String>)> =
                    sqlx::query_as("SELECT atomic_number,label,mass_number,atomic_mass,abundance,stable,half_life,decay FROM isotopes ORDER BY 1,3").fetch_all(pool).await?;
                let mut wtr = csv::Writer::from_path(dir.join("isotopes.csv"))?;
                wtr.write_record(["atomic_number","label","mass_number","atomic_mass","abundance","stable","half_life","decay","locked"])?;
                for r in &rows {
                    wtr.write_record([r.0.to_string(), r.1.clone(), r.2.to_string(), r.3.to_string(), r.4.to_string(),
                        r.5.map(|v| if v != 0 { "true".into() } else { "false".into() }).unwrap_or_default(),
                        r.6.clone().unwrap_or_default(), r.7.clone().unwrap_or_default(), "false".into()])?;
                }
                wtr.flush()?;
                written.push(format!("isotopes.csv ({} rows)", rows.len()));
            }
            ("abundance", ExportMode::Seed) => {
                let rows: Vec<(String,Option<f64>,Option<f64>,Option<f64>,Option<f64>)> =
                    sqlx::query_as("SELECT symbol,crust_ppm,ocean_mg_l,solar_ppma,human_ppm FROM elements ORDER BY atomic_number").fetch_all(pool).await?;
                let map: BTreeMap<String, serde_json::Value> = rows.into_iter()
                    .filter(|r| r.1.is_some() || r.2.is_some() || r.3.is_some() || r.4.is_some())
                    .map(|r| (r.0, serde_json::json!({"crust_ppm":r.1,"ocean_mg_l":r.2,"solar_ppma":r.3,"human_ppm":r.4}))).collect();
                std::fs::write(dir.join("abundance.json"), serde_json::to_string_pretty(&map)? + "\n")?;
                written.push(format!("abundance.json ({} elements)", map.len()));
            }
            ("crystals", ExportMode::Seed) => {
                let rows: Vec<(String,String,String,Option<String>,Option<String>)> =
                    sqlx::query_as("SELECT symbol,label,cif,source,space_group FROM crystal_structures ORDER BY symbol,label").fetch_all(pool).await?;
                let cdir = dir.join("crystals");
                std::fs::create_dir_all(&cdir)?;
                let mut index = Vec::new();
                for (sym, label, cif, source, sg) in &rows {
                    let file = format!("{sym}_{}.cif", label.replace([' ', '/'], "-"));
                    std::fs::write(cdir.join(&file), cif)?;
                    index.push(BTreeMap::from([("symbol".into(),sym.clone()),("label".into(),label.clone()),
                        ("source".into(),source.clone().unwrap_or_default()),("space_group".into(),sg.clone().unwrap_or_default()),
                        ("file".into(),file),("_deleted".into(),"0".into())]));
                }
                write_overlay(&cdir.join("index.csv"), &["symbol","label","source","space_group","file"], &index)?;
                written.push(format!("crystals/ + index.csv ({} structures)", rows.len()));
            }
            ("materials", _) => unreachable!(),
            _ => {}
        }
        if mode == ExportMode::Seed && unit == "materials" {
            // snapshot JSON + CIFs for enriched materials
            #[derive(sqlx::FromRow)]
            struct M { id:String,name:String,formula:String,family:Option<String>,tags:Option<String>,crystal_system:Option<String>,space_group:Option<String>,space_group_number:Option<i64>,nsites:Option<i64>,density:Option<f64>,band_gap:Option<f64>,energy_above_hull:Option<f64>,magnetic_ordering:Option<String>,total_magnetization:Option<f64>,source:String,cif:String,uses:Option<String> }
            let rows: Vec<M> = sqlx::query_as("SELECT id,name,formula,family,tags,crystal_system,space_group,space_group_number,nsites,density,band_gap,energy_above_hull,magnetic_ordering,total_magnetization,source,cif,uses FROM materials WHERE source <> 'seed' ORDER BY name").fetch_all(pool).await?;
            let cdir = dir.join("materials_cif");
            std::fs::create_dir_all(&cdir)?;
            let mut arr = Vec::new();
            for m in &rows {
                let cif_file = format!("materials_cif/{}.cif", m.id.replace('/', "-"));
                if !m.cif.is_empty() { std::fs::write(dir.join(&cif_file), &m.cif)?; }
                arr.push(serde_json::json!({"id":m.id,"name":m.name,"formula":m.formula,"family":m.family,"tags":m.tags,
                    "crystal_system":m.crystal_system,"space_group":m.space_group,"space_group_number":m.space_group_number,
                    "nsites":m.nsites,"density":m.density,"band_gap":m.band_gap,"energy_above_hull":m.energy_above_hull,
                    "magnetic_ordering":m.magnetic_ordering,"total_magnetization":m.total_magnetization,"source":m.source,
                    "cif_file": if m.cif.is_empty() { "" } else { &cif_file },"uses":m.uses}));
            }
            let snap = serde_json::json!({"source":"Materials Project (via periodic-lab dump)","retrieved":now_stamp(),"materials":arr});
            std::fs::write(dir.join("materials_snapshot.json"), serde_json::to_string_pretty(&snap)? + "\n")?;
            written.push(format!("materials_snapshot.json ({} enriched materials)", rows.len()));
        }
        set_baseline(pool, unit, dir, true, false).await?;
    }
    Ok(written)
}

/// Flatten user overlays into the seed files, then remove the overlay files.
/// This is the "push improved data back to GitHub for others" step.
pub async fn apply_overlays(dir: &Path, only: &[String]) -> anyhow::Result<Vec<String>> {
    let mut done = Vec::new();
    for unit in CURATED {
        if !only.is_empty() && !only.iter().any(|u| u == unit) { continue; }
        let overlay_path = dir.join(format!("{unit}-user.csv"));
        if !overlay_path.exists() {
            done.push(format!("{unit}: no overlay file, skipped"));
            continue;
        }
        let merged = merged_curated(unit, dir)?;
        write_seed_curated(unit, &merged, dir)?;
        std::fs::remove_file(&overlay_path)?;
        done.push(format!("{unit}: flattened {} rows into seed file, overlay removed", merged.len()));
    }
    Ok(done)
}

// ---------- fetch spectra (network -> file, pure) ----------
pub async fn fetch_spectra(symbols: &[String], dir: &Path) -> anyhow::Result<usize> {
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).user_agent("periodic-lab").build()?;
    let path = dir.join("spectral_lines.csv");
    let mut all: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    if path.exists() {
        let mut rdr = csv::Reader::from_path(&path)?;
        for rec in rdr.records() {
            let rec = rec?;
            if rec.len() >= 3 {
                if let (Ok(w), Ok(i)) = (rec[1].trim().parse(), rec[2].trim().parse()) {
                    all.entry(rec[0].trim().to_string()).or_default().push((w, i));
                }
            }
        }
    }
    let mut total = 0;
    for sym in symbols {
        let url = reqwest::Url::parse_with_params(
            "https://physics.nist.gov/cgi-bin/ASD/lines1.pl",
            &[("spectra", format!("{sym} I").as_str()), ("limits_type","0"), ("low_w","380"), ("upp_w","780"),
              ("unit","1"), ("format","3"), ("line_out","0"), ("en_unit","0"), ("output","0"),
              ("page_size","100"), ("show_obs_wl","1"), ("order_out","0"), ("show_av","2"),
              ("tsb_value","0"), ("A_out","0"), ("intens_out","on"), ("allowed_out","1"),
              ("forbid_out","1"), ("submit","Retrieve Data")])?;
        let text = http.get(url).send().await?.error_for_status()?.text().await?;
        let lines = sources::parse_nist_lines(&text, 200);
        total += lines.len();
        all.insert(sym.clone(), lines);
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    std::fs::create_dir_all(dir)?;
    let mut wtr = csv::Writer::from_path(&path)?;
    wtr.write_record(["symbol", "wavelength_nm", "intensity"])?;
    for (sym, lines) in &all {
        for (w, i) in lines { wtr.write_record([sym, &w.to_string(), &i.to_string()])?; }
    }
    wtr.flush()?;
    Ok(total)
}

pub fn print_reports(reports: &[UnitReport], check: bool) {
    for r in reports {
        println!("{}: {} file rows, {} db rows (+{} inserted, ~{} updated, ={} unchanged, {} would-prune){}",
            r.name, r.file_rows, r.db_rows, r.inserted, r.updated, r.unchanged, r.would_prune,
            if check && r.pending { "  [pending]" } else { "" });
        for n in &r.notes { println!("  {n}"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(pairs: &[(&str, &str)]) -> OverlayRow {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    #[test]
    fn overlay_merge_override_add_tombstone() {
        let seed = vec![row(&[("name","water"),("family","inorganic")]), row(&[("name","benzene"),("family","aromatic")])];
        let overlay = vec![
            row(&[("name","water"),("family","solvent")]),               // copy-on-write override
            row(&[("name","benzene"),("_deleted","1")]),                 // tombstone
            row(&[("name","my compound"),("family","user")]),            // user add
        ];
        let merged = merge_overlay(seed, overlay, "name");
        assert_eq!(merged.len(), 2);
        assert_eq!(merged.iter().find(|r| r["name"] == "water").unwrap()["family"], "solvent");
        assert!(merged.iter().all(|r| r["name"] != "benzene"));
    }
    #[test]
    fn overlay_export_diff_and_tombstone() {
        let seed = vec![row(&[("name","water"),("family","inorganic"),("tags",""),("formula","H2O"),("uses","")]),
                        row(&[("name","gone"),("family","x"),("tags",""),("formula",""),("uses","")])];
        let db = vec![row(&[("name","water"),("family","solvent"),("tags",""),("formula","H2O"),("uses","")]),
                      row(&[("name","new"),("family","y"),("tags",""),("formula",""),("uses","")])];
        let out = overlay_export_rows(&seed, &db, "name");
        assert_eq!(out.len(), 3); // override + add + tombstone
        assert!(out.iter().any(|r| r["name"] == "gone" && r["_deleted"] == "1"));
    }
    #[test]
    fn diff_counts() {
        let file = vec![row(&[("name","a"),("family","1")]), row(&[("name","b"),("family","2")])];
        let db = vec![row(&[("name","a"),("family","9")]), row(&[("name","c"),("family","3")])];
        assert_eq!(diff_curated(&file, &db, "name"), (1, 1, 0, 1));
    }
}
