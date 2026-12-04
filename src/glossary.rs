//! Hand-written glossary kept in `data/glossary.json`: an array of
//! `{ term, category, definition, see_also: [slug, ...] }`. Reloaded on every start.

use serde::Deserialize;
use sqlx::AnyPool;
use std::path::Path;

pub const DEFAULT_FILE: &str = "data/glossary.json";

#[derive(Deserialize)]
struct Entry {
    term: String,
    category: String,
    definition: String,
    #[serde(default)]
    see_also: Vec<String>,
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Upsert every entry and drop rows no longer in the file. A missing file is not an error.
pub async fn import_file(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let entries: Vec<Entry> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    sqlx::query("DELETE FROM glossary").execute(pool).await?;
    for e in &entries {
        sqlx::query("INSERT INTO glossary (slug, term, category, definition, see_also) VALUES ($1, $2, $3, $4, $5)")
            .bind(slugify(&e.term))
            .bind(e.term.clone())
            .bind(e.category.clone())
            .bind(e.definition.clone())
            .bind(e.see_also.join(","))
            .execute(pool)
            .await?;
    }
    Ok(entries.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Energy above hull"), "energy-above-hull");
        assert_eq!(slugify("F-block"), "f-block");
        assert_eq!(slugify("SMILES"), "smiles");
    }

    #[test]
    fn bundled_file_is_consistent() {
        let entries: Vec<Entry> = serde_json::from_str(include_str!("../data/glossary.json")).unwrap();
        let slugs: std::collections::HashSet<_> = entries.iter().map(|e| slugify(&e.term)).collect();
        assert_eq!(slugs.len(), entries.len(), "duplicate term");
        for e in &entries {
            for s in &e.see_also {
                assert!(slugs.contains(s), "{} -> unknown {s}", e.term);
            }
        }
    }
}
