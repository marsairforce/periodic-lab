//! Locally generated 3D models for molecules PubChem has no 3D conformer for.
//! `tools/` (Python + RDKit) stages `data/molecules_3d/<cid>.sdf`; `import_dir` loads them into the database.
//! A PubChem conformer is never overwritten.

use sqlx::AnyPool;
use std::path::Path;

pub const DEFAULT_DIR: &str = "data/molecules_3d";

/// Load `<cid>.sdf` files for molecules that have no model yet (or whose model is a previously staged one).
/// A missing directory is not an error. Returns the number of models loaded.
pub async fn import_dir(pool: &AnyPool, dir: &Path) -> anyhow::Result<usize> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(0) };
    let mut n = 0;
    for entry in rd {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sdf") {
            continue;
        }
        let Some(cid) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i64>().ok()) else { continue };
        let sdf = std::fs::read_to_string(&path)?;
        let done = sqlx::query(
            "UPDATE molecules SET sdf_3d = $1, model_source = 'rdkit'
             WHERE cid = $2 AND (sdf_3d IS NULL OR sdf_3d = '' OR model_source = 'rdkit')",
        )
        .bind(sdf)
        .bind(cid)
        .execute(pool)
        .await?
        .rows_affected();
        n += done as usize;
    }
    Ok(n)
}
