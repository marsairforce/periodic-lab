//! Crystal-structure importers: COD (CIF download) and Materials Project (JSON structure -> CIF).
use anyhow::{Context, bail};
use serde_json::Value;
use sqlx::AnyPool;
use std::time::Duration;

fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("periodic-lab")
        .build()?)
}

/// GET with retries (3 attempts, exponential backoff) for flaky hosts like COD.
async fn get_text(http: &reqwest::Client, url: &str) -> anyhow::Result<String> {
    let mut delay = Duration::from_secs(2);
    let mut last = None;
    for attempt in 1..=3 {
        match http.get(url).send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => match r.text().await {
                Ok(t) => return Ok(t),
                Err(e) => last = Some(e),
            },
            Err(e) => last = Some(e),
        }
        if attempt < 3 {
            eprintln!("request failed (attempt {attempt}/3), retrying in {delay:?}: {url}");
            tokio::time::sleep(delay).await;
            delay *= 2;
        }
    }
    Err(anyhow::Error::from(last.unwrap()).context(format!("giving up on {url}")))
}

/// COD base URL, overridable via COD_BASE_URL (e.g. a mirror), no trailing slash.
fn cod_base() -> String {
    std::env::var("COD_BASE_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "https://www.crystallography.net/cod".into())
        .trim_end_matches('/')
        .to_string()
}

async fn store(pool: &AnyPool, symbol: &str, label: &str, cif: &str, source: &str, sg: Option<&str>) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO crystal_structures (symbol, label, cif, source, space_group) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (symbol, label) DO UPDATE SET cif=excluded.cif, source=excluded.source, space_group=excluded.space_group",
    )
    .bind(symbol)
    .bind(label)
    .bind(cif)
    .bind(source)
    .bind(sg)
    .execute(pool)
    .await?;
    Ok(())
}

/// Extract a CIF scalar like `_symmetry_space_group_name_H-M 'F m -3 m'`.
fn cif_tag(cif: &str, tag: &str) -> Option<String> {
    cif.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(tag)?.trim();
        (!rest.is_empty()).then(|| rest.trim_matches(['\'', '"']).to_string())
    })
}

/// True if the CIF's formula is a single element `sym` (e.g. `Fe` or `Fe 2`).
fn is_elemental(cif: &str, sym: &str) -> bool {
    cif_tag(cif, "_chemical_formula_sum")
        .map(|f| f.split_whitespace().next().is_some_and(|el| el == sym) && f.split_whitespace().count() <= 2)
        .unwrap_or(false)
}

/// COD: `arg` is a numeric COD id, or an element symbol (searches single-element entries).
pub async fn import_cod(pool: &AnyPool, symbols_or_ids: &[String], max: usize) -> anyhow::Result<usize> {
    let http = client()?;
    let base = cod_base();
    let mut n = 0;
    for arg in symbols_or_ids {
        let (sym_hint, ids): (Option<&str>, Vec<String>) = if arg.chars().all(|c| c.is_ascii_digit()) {
            (None, vec![arg.clone()])
        } else {
            let url = format!("{base}/result?el1={arg}&nel=1&format=urls&max_results={max}");
            let body = get_text(&http, &url).await?;
            let ids = body
                .lines()
                .filter_map(|l| l.trim().rsplit('/').next()?.strip_suffix(".cif").map(String::from))
                .collect();
            (Some(arg.as_str()), ids)
        };
        for id in ids {
            let cif = get_text(&http, &format!("{base}/{id}.cif")).await?;
            let sym = match sym_hint {
                Some(s) => s.to_string(),
                None => cif_tag(&cif, "_chemical_formula_sum")
                    .and_then(|f| f.split_whitespace().next().map(String::from))
                    .context("no _chemical_formula_sum")?,
            };
            if !is_elemental(&cif, &sym) {
                eprintln!("skip COD {id}: not a single-element structure");
                continue;
            }
            let sg = cif_tag(&cif, "_symmetry_space_group_name_H-M");
            store(pool, &sym, &format!("cod-{id}"), &cif, "COD", sg.as_deref()).await?;
            n += 1;
        }
    }
    Ok(n)
}

/// Build a P1 CIF from a Materials Project / pymatgen structure dict.
pub fn mp_structure_to_cif(name: &str, s: &Value) -> anyhow::Result<String> {
    let l = &s["lattice"];
    let f = |k: &str| l[k].as_f64().with_context(|| format!("lattice.{k}"));
    let mut out = format!(
        "data_{name}\n_symmetry_space_group_name_H-M 'P 1'\n_symmetry_Int_Tables_number 1\n\
         _cell_length_a {}\n_cell_length_b {}\n_cell_length_c {}\n\
         _cell_angle_alpha {}\n_cell_angle_beta {}\n_cell_angle_gamma {}\n\
         loop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\n",
        f("a")?, f("b")?, f("c")?, f("alpha")?, f("beta")?, f("gamma")?
    );
    for (i, site) in s["sites"].as_array().context("sites")?.iter().enumerate() {
        let el = site["species"][0]["element"].as_str().context("site element")?;
        let abc: Vec<f64> = site["abc"].as_array().context("abc")?.iter().filter_map(Value::as_f64).collect();
        if abc.len() != 3 {
            bail!("bad abc");
        }
        out.push_str(&format!("{el}{} {el} {:.6} {:.6} {:.6}\n", i + 1, abc[0], abc[1], abc[2]));
    }
    Ok(out)
}

/// Materials Project: lowest-energy-above-hull single-element polymorphs per symbol. Needs `MP_API_KEY`.
pub async fn import_mp(pool: &AnyPool, symbols: &[String], limit: usize) -> anyhow::Result<usize> {
    let key = std::env::var("MP_API_KEY").ok().filter(|k| !k.is_empty()).context("MP_API_KEY not set in .env")?;
    let http = client()?;
    let mut n = 0;
    for sym in symbols {
        let v: Value = http
            .get("https://api.materialsproject.org/materials/summary/")
            .header("X-API-KEY", &key)
            .query(&[
                ("chemsys", sym.as_str()),
                ("_fields", "material_id,structure,symmetry,energy_above_hull"),
                ("_sort_fields", "energy_above_hull"),
                ("_limit", &limit.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        for d in v["data"].as_array().context("no data array")? {
            let id = d["material_id"].as_str().context("material_id")?;
            let sg = d["symmetry"]["symbol"].as_str();
            let cif = mp_structure_to_cif(id, &d["structure"])?;
            let label = match sg { Some(s) => format!("{id} {s}"), None => id.to_string() };
            store(pool, sym, &label, &cif, "Materials Project", sg).await?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mp_json_to_cif() {
        let s: Value = serde_json::json!({
            "lattice": {"a": 2.83, "b": 2.83, "c": 2.83, "alpha": 90.0, "beta": 90.0, "gamma": 90.0},
            "sites": [{"species": [{"element": "Fe", "occu": 1}], "abc": [0.0, 0.0, 0.0]},
                      {"species": [{"element": "Fe", "occu": 1}], "abc": [0.5, 0.5, 0.5]}]
        });
        let cif = mp_structure_to_cif("mp-13", &s).unwrap();
        assert!(cif.contains("_cell_length_a 2.83"));
        assert!(cif.contains("Fe2 Fe 0.500000 0.500000 0.500000"));
    }

    #[test]
    fn cif_helpers() {
        let c = "_chemical_formula_sum 'Fe'\n_symmetry_space_group_name_H-M 'I m -3 m'\n";
        assert!(is_elemental(c, "Fe"));
        assert!(!is_elemental("_chemical_formula_sum 'Fe2 O3'\n", "Fe"));
        assert_eq!(cif_tag(c, "_symmetry_space_group_name_H-M").as_deref(), Some("I m -3 m"));
    }
}
