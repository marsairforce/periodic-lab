//! Offline seed rows for molecules and materials, loaded at startup from the bundled seed lists
//! (`data/molecules.txt`, `data/materials.txt`) so a fresh checkout has populated pages before any
//! network importer runs. A seed row carries only what the seed file knows (name, family, tags, and
//! for materials the formula); structure data (SMILES/CIF) stays empty until `import-molecules` /
//! `import-materials` enriches it. Seed rows are recognisable: molecules get a negative CID,
//! materials get a `seed:` id and `source = 'seed'`; the API exposes both as `seed_only`.
//!
//! Seeding is idempotent and never touches an enriched row: if a real row with the same name
//! already exists, the seed entry is skipped (and any leftover seed row is absorbed into it).
//! When an importer later enriches an entry it calls `absorb_*_seed`, which carries the seed
//! row's labels/description over to the real row and deletes the seed row, so no duplicates remain.

use crate::sources::{MaterialSeed, parse_material_line, parse_seed_line};
use anyhow::Context;
use sqlx::AnyPool;
use std::path::Path;

pub const MOLECULES_FILE: &str = "data/molecules.txt";
pub const MATERIALS_FILE: &str = "data/materials.txt";

/// Stable negative CID for a seed molecule, derived from its name (FNV-1a) so restarts and
/// re-seeds always agree on the same row. Real PubChem CIDs are positive, so no collision.
fn seed_cid(name: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    -((h % 9_000_000_000_000_000) as i64 + 1)
}

/// `seed:gallium-arsenide` style id for a seed material, from its display name.
fn seed_material_id(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("seed:{}", slug.trim_matches('-'))
}

/// Insert seed rows for every entry in the molecules seed file that has no row yet.
/// Returns how many rows were newly inserted. A missing file is not an error.
pub async fn seed_molecules(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut inserted = 0;
    for e in text.lines().filter_map(parse_seed_line) {
        // any existing rows for this name: (cid,) — a positive CID means it is already enriched
        let rows: Vec<(i64,)> = sqlx::query_as("SELECT cid FROM molecules WHERE LOWER(name) = LOWER($1)")
            .bind(&e.query)
            .fetch_all(pool)
            .await?;
        if let Some((cid,)) = rows.iter().find(|(cid,)| *cid > 0) {
            absorb_molecule_seed(pool, *cid, &[&e.query]).await?;
            continue;
        }
        if let Some((cid,)) = rows.first() {
            // seed row already there: refresh its labels from the (curated) seed file
            sqlx::query("UPDATE molecules SET family = $1, tags = $2 WHERE cid = $3")
                .bind(&e.family)
                .bind(&e.tags)
                .bind(cid)
                .execute(pool)
                .await?;
            continue;
        }
        // insert, probing downwards in the unlikely event of a hash collision with another name
        let mut cid = seed_cid(&e.query);
        loop {
            let clash: Option<(String,)> = sqlx::query_as("SELECT name FROM molecules WHERE cid = $1")
                .bind(cid)
                .fetch_optional(pool)
                .await?;
            match clash {
                None => break,
                Some((name,)) if name.eq_ignore_ascii_case(&e.query) => break,
                Some(_) => cid -= 1,
            }
        }
        let done = sqlx::query(
            "INSERT INTO molecules (cid, name, formula, smiles, family, tags) VALUES ($1,$2,'','',$3,$4)
             ON CONFLICT (cid) DO NOTHING",
        )
        .bind(cid)
        .bind(&e.query)
        .bind(&e.family)
        .bind(&e.tags)
        .execute(pool)
        .await?
        .rows_affected();
        inserted += done as usize;
    }
    Ok(inserted)
}

/// Carry a seed molecule's labels/description into the enriched row `cid` (filling only blanks)
/// and delete the seed row. Matches seed rows by any of `names` (seed-file name, PubChem title).
pub async fn absorb_molecule_seed(pool: &AnyPool, cid: i64, names: &[&str]) -> anyhow::Result<()> {
    if cid < 0 {
        return Ok(());
    }
    for name in names {
        let seeds: Vec<(i64, Option<String>, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT cid, family, tags, uses FROM molecules WHERE cid < 0 AND LOWER(name) = LOWER($1)")
                .bind(name)
                .fetch_all(pool)
                .await?;
        for (seed_cid, family, tags, uses) in seeds {
            sqlx::query(
                "UPDATE molecules SET family = COALESCE(family, $1), tags = COALESCE(tags, $2),
                    uses = COALESCE(uses, $3) WHERE cid = $4",
            )
            .bind(family)
            .bind(tags)
            .bind(uses)
            .bind(cid)
            .execute(pool)
            .await?;
            sqlx::query("DELETE FROM molecules WHERE cid = $1").bind(seed_cid).execute(pool).await?;
        }
    }
    Ok(())
}

/// Merge duplicate seed lines for the same material (same display name, different tags — e.g. two
/// MgO lines) into one entry with the union of their tags, mirroring what the importer would
/// otherwise collapse into a single Materials Project row.
fn merge_material_seeds(seeds: Vec<MaterialSeed>) -> Vec<MaterialSeed> {
    let mut out: Vec<MaterialSeed> = Vec::new();
    for s in seeds {
        let name = s.name.clone().unwrap_or_else(|| s.formula.clone());
        if let Some(prev) = out.iter_mut().find(|p| p.name.clone().unwrap_or_else(|| p.formula.clone()).eq_ignore_ascii_case(&name)) {
            let mut tags: Vec<String> = prev.tags.iter().flat_map(|t| t.split(',')).map(String::from).collect();
            for t in s.tags.iter().flat_map(|t| t.split(',')) {
                if !tags.iter().any(|x| x == t) {
                    tags.push(t.to_string());
                }
            }
            prev.tags = (!tags.is_empty()).then(|| tags.join(","));
            if prev.family.is_none() {
                prev.family = s.family;
            }
            if prev.mp_id.is_none() {
                prev.mp_id = s.mp_id;
            }
        } else {
            out.push(s);
        }
    }
    out
}

/// Insert seed rows for every entry in the materials seed file that has no row yet.
/// Returns how many rows were newly inserted. A missing file is not an error.
pub async fn seed_materials(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let seeds = merge_material_seeds(text.lines().filter_map(parse_material_line).collect());
    let mut inserted = 0;
    for m in &seeds {
        let name = m.name.clone().unwrap_or_else(|| m.formula.clone());
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, source FROM materials WHERE LOWER(name) = LOWER($1)")
                .bind(&name)
                .fetch_all(pool)
                .await?;
        if let Some((id, _)) = rows.iter().find(|(_, source)| source != "seed") {
            absorb_material_seed(pool, id, &name).await?;
            continue;
        }
        if let Some((id, _)) = rows.first() {
            sqlx::query("UPDATE materials SET formula = $1, family = $2, tags = $3 WHERE id = $4")
                .bind(&m.formula)
                .bind(&m.family)
                .bind(&m.tags)
                .bind(id)
                .execute(pool)
                .await?;
            continue;
        }
        let done = sqlx::query(
            "INSERT INTO materials (id, name, formula, family, tags, source, cif) VALUES ($1,$2,$3,$4,$5,'seed','')
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(seed_material_id(&name))
        .bind(&name)
        .bind(&m.formula)
        .bind(&m.family)
        .bind(&m.tags)
        .execute(pool)
        .await?
        .rows_affected();
        inserted += done as usize;
    }
    Ok(inserted)
}

/// Carry a seed material's labels/description into the enriched row `id` (filling only blanks)
/// and delete the seed row.
pub async fn absorb_material_seed(pool: &AnyPool, id: &str, name: &str) -> anyhow::Result<()> {
    let seeds: Vec<(String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT id, family, tags, uses FROM materials WHERE source = 'seed' AND LOWER(name) = LOWER($1)")
            .bind(name)
            .fetch_all(pool)
            .await?;
    for (seed_id, family, tags, uses) in seeds {
        if seed_id == id {
            continue;
        }
        sqlx::query(
            "UPDATE materials SET family = COALESCE(family, $1), tags = COALESCE(tags, $2),
                uses = COALESCE(uses, $3) WHERE id = $4",
        )
        .bind(family)
        .bind(tags)
        .bind(uses)
        .bind(id)
        .execute(pool)
        .await?;
        sqlx::query("DELETE FROM materials WHERE id = $1").bind(seed_id).execute(pool).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_ids_are_stable_and_recognisable() {
        assert!(seed_cid("water") < 0);
        assert_eq!(seed_cid("Water"), seed_cid("water"));
        assert_ne!(seed_cid("water"), seed_cid("ethanol"));
        assert_eq!(seed_material_id("Gallium arsenide"), "seed:gallium-arsenide");
        assert_eq!(seed_material_id("YBCO"), "seed:ybco");
    }

    #[test]
    fn merges_duplicate_material_lines() {
        let seeds = vec![
            parse_material_line("MgO | Magnesium oxide | oxide | superconductor, substrate").unwrap(),
            parse_material_line("MgO | Magnesium oxide | oxide | insulator, substrate").unwrap(),
            parse_material_line("GaAs | Gallium arsenide | compound semiconductor | semiconductor").unwrap(),
        ];
        let merged = merge_material_seeds(seeds);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].tags.as_deref(), Some("superconductor,substrate,insulator"));
    }

    /// Seed a throwaway database twice: counts stay put, an enriched row is never overwritten,
    /// and absorbing a seed row preserves its labels on the real row.
    #[tokio::test]
    async fn seeding_is_idempotent_and_never_overwrites_enriched_rows() {
        sqlx::any::install_default_drivers();
        let pool = sqlx::any::AnyPoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let dir = std::env::temp_dir().join(format!("periodic-lab-seed-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mol_file = dir.join("molecules.txt");
        let mat_file = dir.join("materials.txt");
        std::fs::write(&mol_file, "water | inorganic | solvent\nethanol | alcohol | solvent, fuel\n").unwrap();
        std::fs::write(&mat_file, "GaAs | Gallium arsenide | compound semiconductor | semiconductor\nMgO | Magnesium oxide | oxide | substrate\nMgO | Magnesium oxide | oxide | insulator\n").unwrap();

        assert_eq!(seed_molecules(&pool, &mol_file).await.unwrap(), 2);
        assert_eq!(seed_materials(&pool, &mat_file).await.unwrap(), 2); // MgO lines merge
        // second run inserts nothing and duplicates nothing
        assert_eq!(seed_molecules(&pool, &mol_file).await.unwrap(), 0);
        assert_eq!(seed_materials(&pool, &mat_file).await.unwrap(), 0);
        let (mols,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM molecules").fetch_one(&pool).await.unwrap();
        let (mats,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM materials").fetch_one(&pool).await.unwrap();
        assert_eq!((mols, mats), (2, 2));

        // simulate the PubChem importer enriching "water" (ad-hoc: no labels of its own)
        sqlx::query("UPDATE molecules SET uses = 'A solvent.' WHERE name = 'water'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO molecules (cid, name, formula, smiles) VALUES (962, 'water', 'H2O', 'O')")
            .execute(&pool)
            .await
            .unwrap();
        absorb_molecule_seed(&pool, 962, &["water"]).await.unwrap();
        let row: (String, Option<String>, Option<String>) =
            sqlx::query_as("SELECT formula, family, uses FROM molecules WHERE cid = 962").fetch_one(&pool).await.unwrap();
        assert_eq!(row, ("H2O".into(), Some("inorganic".into()), Some("A solvent.".into())));
        // re-seeding after enrichment neither resurrects the seed row nor touches the real one
        assert_eq!(seed_molecules(&pool, &mol_file).await.unwrap(), 0);
        let (mols,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM molecules").fetch_one(&pool).await.unwrap();
        assert_eq!(mols, 2);

        // same for a material enriched from Materials Project
        sqlx::query(
            "INSERT INTO materials (id, name, formula, source, cif) VALUES ('mp-2534', 'Gallium arsenide', 'GaAs', 'Materials Project', 'data_x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        absorb_material_seed(&pool, "mp-2534", "Gallium arsenide").await.unwrap();
        let row: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT family, tags FROM materials WHERE id = 'mp-2534'").fetch_one(&pool).await.unwrap();
        assert_eq!(row, (Some("compound semiconductor".into()), Some("semiconductor".into())));
        assert_eq!(seed_materials(&pool, &mat_file).await.unwrap(), 0);
        let (mats,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM materials").fetch_one(&pool).await.unwrap();
        assert_eq!(mats, 2);

        std::fs::remove_dir_all(&dir).ok();
    }
}
