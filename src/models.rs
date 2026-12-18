//! Bundled 3D models in `data/molecules_3d/<cid>.sdf`.
//!
//! Two provenances share the directory: PubChem 3D conformers (fetched by
//! `fetch molecules --3d`) and RDKit-computed geometries staged by `tools/`
//! for compounds PubChem has no conformer for. `index.csv` in the same
//! directory records `cid,source,retrieved` per file; files not listed in
//! the index default to `rdkit` (the original contents of the directory).
//! A PubChem conformer is never overwritten by an RDKit model.

use sqlx::AnyPool;
use std::collections::BTreeMap;
use std::path::Path;

pub const DEFAULT_DIR: &str = "data/molecules_3d";
pub const INDEX_FILE: &str = "index.csv";

/// One row of `data/molecules_3d/index.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelIndexEntry {
    pub cid: i64,
    /// `pubchem` or `rdkit`.
    pub source: String,
    /// Retrieval/generation date (YYYY-MM-DD); empty when unknown (the
    /// original RDKit models predate the index).
    pub retrieved: String,
}

/// Parse index.csv text (`cid,source,retrieved`, `#` comments allowed).
/// Malformed lines are an error: provenance data should be fixed, not ignored.
pub fn parse_index(text: &str) -> anyhow::Result<BTreeMap<i64, ModelIndexEntry>> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line == "cid,source,retrieved" {
            continue;
        }
        let mut parts = line.split(',').map(str::trim);
        let cid: i64 = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| anyhow::anyhow!("{}:{}: bad cid in {line:?}", INDEX_FILE, i + 1))?;
        let source = parts.next().unwrap_or_default().to_string();
        if source != "pubchem" && source != "rdkit" {
            anyhow::bail!("{}:{}: source must be pubchem|rdkit, got {source:?}", INDEX_FILE, i + 1);
        }
        let retrieved = parts.next().unwrap_or_default().to_string();
        out.insert(cid, ModelIndexEntry { cid, source, retrieved });
    }
    Ok(out)
}

/// Read the index if present; a missing index is not an error.
pub fn read_index(dir: &Path) -> anyhow::Result<BTreeMap<i64, ModelIndexEntry>> {
    match std::fs::read_to_string(dir.join(INDEX_FILE)) {
        Ok(text) => parse_index(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

/// Write the index sorted by CID, with a provenance header.
pub fn write_index(dir: &Path, index: &BTreeMap<i64, ModelIndexEntry>) -> anyhow::Result<()> {
    let mut text = String::from(
        "# 3D model provenance for data/molecules_3d/<cid>.sdf\n\
         # pubchem = PubChem PUG REST 3D conformer (fetch molecules --3d)\n\
         # rdkit   = computed geometry from tools/ (PubChem has no conformer)\n\
         cid,source,retrieved\n",
    );
    for e in index.values() {
        text.push_str(&format!("{},{},{}\n", e.cid, e.source, e.retrieved));
    }
    std::fs::write(dir.join(INDEX_FILE), text)?;
    Ok(())
}

/// Source for a model file: index wins; unlisted files are the original
/// RDKit-staged models.
pub fn source_for(index: &BTreeMap<i64, ModelIndexEntry>, cid: i64) -> &str {
    index.get(&cid).map(|e| e.source.as_str()).unwrap_or("rdkit")
}

/// Load `<cid>.sdf` files into molecules. PubChem conformers replace RDKit
/// models and empty slots; RDKit models only fill empty slots or refresh
/// previous RDKit models — never a PubChem conformer. A missing directory
/// is not an error. Returns the number of models loaded.
pub async fn import_dir(pool: &AnyPool, dir: &Path) -> anyhow::Result<usize> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(0) };
    let index = read_index(dir)?;
    let mut files: Vec<(i64, std::path::PathBuf)> = Vec::new();
    for entry in rd {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sdf") {
            continue;
        }
        let Some(cid) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i64>().ok()) else { continue };
        files.push((cid, path));
    }
    files.sort();
    let mut n = 0;
    for (cid, path) in files {
        let source = source_for(&index, cid);
        let sdf = std::fs::read_to_string(&path)?;
        let done = sqlx::query(
            "UPDATE molecules SET sdf_3d = $1, model_source = $2
             WHERE cid = $3 AND ($2 = 'pubchem' OR sdf_3d IS NULL OR sdf_3d = '' OR model_source = 'rdkit')",
        )
        .bind(sdf)
        .bind(source)
        .bind(cid)
        .execute(pool)
        .await?
        .rows_affected();
        n += done as usize;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_parse_and_defaults() {
        let idx = parse_index("# comment\ncid,source,retrieved\n962,pubchem,2026-12-18\n4873,rdkit,\n").unwrap();
        assert_eq!(idx.len(), 2);
        assert_eq!(source_for(&idx, 962), "pubchem");
        assert_eq!(source_for(&idx, 4873), "rdkit");
        assert_eq!(source_for(&idx, 12345), "rdkit");
        assert!(parse_index("962,guess,2026-12-18\n").is_err());
        assert!(parse_index("notacid,pubchem,\n").is_err());
    }
}
