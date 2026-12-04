//! One-line "what is it for" descriptions, hand-written and kept in `data/{molecule,material}_uses.json`
//! as a flat `{ "name": "text" }` object (keys match the `name` column, case-insensitively).

use sqlx::AnyPool;
use std::collections::BTreeMap;
use std::path::Path;

pub const MOLECULES_FILE: &str = "data/molecule_uses.json";
pub const MATERIALS_FILE: &str = "data/material_uses.json";

/// Parse the JSON object, ignoring keys that start with `_` (comments).
pub fn parse(text: &str) -> anyhow::Result<BTreeMap<String, String>> {
    let mut m: BTreeMap<String, String> = serde_json::from_str(text)?;
    m.retain(|k, v| !k.starts_with('_') && !v.trim().is_empty());
    Ok(m)
}

/// Set `uses` for every matching row of `table` ("molecules" or "materials"). Returns (updated, unmatched names).
/// A missing file is not an error. Names in the file with no matching row are reported, not fatal.
pub async fn import_file(pool: &AnyPool, table: &'static str, path: &Path) -> anyhow::Result<(usize, Vec<String>)> {
    if !path.exists() {
        return Ok((0, Vec::new()));
    }
    let entries = parse(&std::fs::read_to_string(path)?)?;
    let (mut n, mut unmatched) = (0, Vec::new());
    for (name, text) in entries {
        let done = sqlx::query(&format!("UPDATE {table} SET uses = $1 WHERE LOWER(name) = LOWER($2)"))
            .bind(text.trim().to_string())
            .bind(name.clone())
            .execute(pool)
            .await?
            .rows_affected();
        if done == 0 {
            unmatched.push(name);
        }
        n += done as usize;
    }
    Ok((n, unmatched))
}

/// Load both files, printing a count (and any unmatched names) for each.
pub async fn import_all(pool: &AnyPool) -> anyhow::Result<()> {
    for (table, file) in [("molecules", MOLECULES_FILE), ("materials", MATERIALS_FILE)] {
        let (n, unmatched) = import_file(pool, table, Path::new(file)).await?;
        println!("loaded {n} {table} descriptions");
        if !unmatched.is_empty() && n > 0 {
            // normal on a fresh database: the rows arrive later with the importers
            eprintln!("  note: {} entries in {file} have no matching row yet", unmatched.len());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn skips_comments_and_blanks() {
        let m = super::parse(r#"{"_comment": "x", "water": "A solvent.", "empty": " "}"#).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m["water"], "A solvent.");
    }
}
