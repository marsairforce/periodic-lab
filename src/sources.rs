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

/// Build a P1 CIF from a Materials Project / pymatgen structure dict, exactly as given (primitive cell).
fn mp_structure_to_cif_raw(name: &str, s: &Value) -> anyhow::Result<String> {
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

pub const SYMBOLS: [&str; 118] = [
    "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S", "Cl", "Ar", "K", "Ca",
    "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Y",
    "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd", "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce",
    "Pr", "Nd", "Pm", "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir",
    "Pt", "Au", "Hg", "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm",
    "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh", "Fl", "Mc",
    "Lv", "Ts", "Og",
];

/// Convert an MP structure (usually a *primitive* cell) into the standardized *conventional* cell using moyo's
/// symmetry analysis, e.g. 2-atom zinc-blende GaAs -> the familiar 8-atom cubic cell. Returns (CIF, atom count).
/// Disordered sites use their first species. Fails (callers fall back to the raw cell) on odd input.
pub fn standardized_cif(name: &str, s: &Value) -> anyhow::Result<(String, usize)> {
    use moyo::{MoyoDataset, base::{AngleTolerance, Cell, Lattice}, data::Setting};
    let l = &s["lattice"];
    let f = |k: &str| l[k].as_f64().with_context(|| format!("lattice.{k}"));
    let (a, b, c) = (f("a")?, f("b")?, f("c")?);
    let (al, be, ga) = (f("alpha")?.to_radians(), f("beta")?.to_radians(), f("gamma")?.to_radians());
    // standard orientation: a along x, b in the xy plane
    let cx = c * be.cos();
    let cy = c * (al.cos() - be.cos() * ga.cos()) / ga.sin();
    let cz = (c * c - cx * cx - cy * cy).max(0.0).sqrt();
    let lattice = Lattice::from_basis([[a, 0.0, 0.0], [b * ga.cos(), b * ga.sin(), 0.0], [cx, cy, cz]]);

    let (mut positions, mut numbers) = (Vec::new(), Vec::new());
    for site in s["sites"].as_array().context("sites")? {
        let el = site["species"][0]["element"].as_str().context("site element")?;
        let z = SYMBOLS.iter().position(|x| *x == el).with_context(|| format!("unknown element {el}"))? as i32 + 1;
        let abc: Vec<f64> = site["abc"].as_array().context("abc")?.iter().filter_map(Value::as_f64).collect();
        if abc.len() != 3 {
            bail!("bad abc");
        }
        positions.push(moyo::base::Position::new(abc[0], abc[1], abc[2]));
        numbers.push(z);
    }
    let ds = MoyoDataset::new(&Cell::new(lattice, positions, numbers), 1e-2, AngleTolerance::Default, Setting::Standard, true)
        .map_err(|e| anyhow::anyhow!("symmetry search failed: {e:?}"))?;
    let std = &ds.std_cell;

    let v = |i: usize| (std.lattice.basis[(0, i)], std.lattice.basis[(1, i)], std.lattice.basis[(2, i)]);
    let len = |p: (f64, f64, f64)| (p.0 * p.0 + p.1 * p.1 + p.2 * p.2).sqrt();
    let ang = |p: (f64, f64, f64), q: (f64, f64, f64)| {
        ((p.0 * q.0 + p.1 * q.1 + p.2 * q.2) / (len(p) * len(q))).clamp(-1.0, 1.0).acos().to_degrees()
    };
    let (va, vb, vc) = (v(0), v(1), v(2));
    let mut out = format!(
        "data_{name}\n_symmetry_space_group_name_H-M 'P 1'\n_symmetry_Int_Tables_number 1\n\
         _cell_length_a {:.5}\n_cell_length_b {:.5}\n_cell_length_c {:.5}\n\
         _cell_angle_alpha {:.4}\n_cell_angle_beta {:.4}\n_cell_angle_gamma {:.4}\n\
         loop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\n",
        len(va), len(vb), len(vc), ang(vb, vc), ang(va, vc), ang(va, vb)
    );
    for (i, (pos, z)) in std.positions.iter().zip(&std.numbers).enumerate() {
        let el = SYMBOLS.get((*z - 1) as usize).context("atomic number")?;
        let w = |x: f64| { let r = x.rem_euclid(1.0); if r > 1.0 - 1e-6 { 0.0 } else { r } };
        out.push_str(&format!("{el}{} {el} {:.6} {:.6} {:.6}\n", i + 1, w(pos.x), w(pos.y), w(pos.z)));
    }
    Ok((out, std.positions.len()))
}

/// Preferred converter: standardized conventional cell, falling back to the raw cell if symmetry analysis fails.
pub fn mp_structure_to_cif(name: &str, s: &Value) -> anyhow::Result<String> {
    match standardized_cif(name, s) {
        Ok((cif, _)) => Ok(cif),
        Err(e) => {
            eprintln!("note: {name}: using raw cell ({e:#})");
            mp_structure_to_cif_raw(name, s)
        }
    }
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
        assert!(cif.contains("_cell_length_a 2.83"), "{cif}");
        assert!(cif.contains("Fe2 Fe 0.500000 0.500000 0.500000"), "{cif}");
    }

    #[test]
    fn cif_helpers() {
        let c = "_chemical_formula_sum 'Fe'\n_symmetry_space_group_name_H-M 'I m -3 m'\n";
        assert!(is_elemental(c, "Fe"));
        assert!(!is_elemental("_chemical_formula_sum 'Fe2 O3'\n", "Fe"));
        assert_eq!(cif_tag(c, "_symmetry_space_group_name_H-M").as_deref(), Some("I m -3 m"));
    }
}

// ---------------------------------------------------------------- NIST ASD emission lines

/// Leading number of a NIST cell like `"540bl*"` -> 540.0.
fn leading_number(s: &str) -> Option<f64> {
    let s = s.trim().trim_matches('"').trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '-' || c == '+')).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// Parse NIST ASD tab-delimited output (nm, visible range): keep allowed transitions that have an
/// intensity, return the `keep` strongest as (wavelength_nm, intensity), sorted by wavelength.
pub fn parse_nist_lines(tsv: &str, keep: usize) -> Vec<(f64, f64)> {
    let mut lines = tsv.lines();
    if !lines.next().is_some_and(|h| h.starts_with("obs_wl")) {
        return Vec::new(); // error page / unknown spectrum
    }
    let mut rows: Vec<(f64, f64)> = lines
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            // columns: wavelength, intens, Aki, Acc, Type — Type is set for forbidden (E2/M1/...) lines
            if c.len() >= 5 && !c[4].trim().is_empty() {
                return None;
            }
            let wl = leading_number(c.first()?)?;
            let inten = leading_number(c.get(1)?)?;
            (inten > 0.0).then_some((wl, inten))
        })
        .collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows.truncate(keep);
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.dedup_by(|a, b| a.0 == b.0);
    rows
}

/// NIST ASD: neutral-atom (`X I`) emission lines in 380–780 nm, strongest 200 per element.
pub async fn import_spectra(pool: &AnyPool, symbols: &[String]) -> anyhow::Result<usize> {
    let http = client()?;
    let mut total = 0;
    for sym in symbols {
        let url = reqwest::Url::parse_with_params(
            "https://physics.nist.gov/cgi-bin/ASD/lines1.pl",
            &[
                ("spectra", format!("{sym} I").as_str()),
                ("limits_type", "0"), ("low_w", "380"), ("upp_w", "780"), ("unit", "1"),
                ("format", "3"), ("line_out", "0"), ("en_unit", "0"), ("output", "0"),
                ("page_size", "100"), ("show_obs_wl", "1"), ("order_out", "0"), ("show_av", "2"),
                ("tsb_value", "0"), ("A_out", "0"), ("intens_out", "on"), ("allowed_out", "1"),
                ("forbid_out", "1"), ("submit", "Retrieve Data"),
            ],
        )?;
        let lines = parse_nist_lines(&get_text(&http, url.as_str()).await?, 200);
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM spectral_lines WHERE symbol = $1").bind(sym).execute(&mut *tx).await?;
        for (wl, inten) in &lines {
            sqlx::query("INSERT INTO spectral_lines (symbol, wavelength_nm, intensity) VALUES ($1,$2,$3)")
                .bind(sym)
                .bind(*wl)
                .bind(*inten)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        total += lines.len();
    }
    Ok(total)
}

#[cfg(test)]
mod nist_tests {
    use super::*;

    #[test]
    fn parses_flags_filters_forbidden_and_keeps_strongest() {
        let tsv = "obs_wl_air(nm)\tintens\tAki(s^-1)\tAcc\tType\t\n\
            \"410.17\"\t\"70000\"\t\"9.7e5\"\t\"AAA\"\t\t\n\
            \"410.20\"\t\"\"\t\"\"\t\t\"E2\"\t\n\
            \"486.13\"\t\"540bl*\"\t\"\"\t\t\t\n\
            \"500.00\"\t\"5\"\t\"\"\t\t\t\n\
            \"656.28\"\t\"500000\"\t\"4.4e7\"\t\"AAA\"\t\t\n";
        assert_eq!(parse_nist_lines(tsv, 10), vec![(410.17, 70000.0), (486.13, 540.0), (500.0, 5.0), (656.28, 500000.0)]);
        assert_eq!(parse_nist_lines(tsv, 2), vec![(410.17, 70000.0), (656.28, 500000.0)]);
        assert!(parse_nist_lines("<html>Input Error", 10).is_empty());
    }
}

// ---------------------------------------------------------------- PubChem molecules

/// GET a PubChem URL, retrying with backoff while the server answers 429/503 ("server busy"). Other statuses,
/// including 404, are returned for the caller to interpret.
async fn get_pubchem(http: &reqwest::Client, url: &str) -> anyhow::Result<reqwest::Response> {
    for attempt in 0..5u64 {
        let r = http.get(url).send().await?;
        if matches!(r.status(), reqwest::StatusCode::TOO_MANY_REQUESTS | reqwest::StatusCode::SERVICE_UNAVAILABLE) {
            tokio::time::sleep(Duration::from_secs(2 << attempt)).await;
            continue;
        }
        return Ok(r);
    }
    anyhow::bail!("PubChem stayed busy for {url}")
}

/// The lightweight PubChem properties the app stores for a molecule (everything but the 3D SDF).
pub struct PubChemProps {
    pub cid: i64,
    pub title: Option<String>,
    pub iupac_name: Option<String>,
    pub formula: String,
    pub molecular_weight: Option<f64>,
    pub smiles: String,
    pub inchikey: Option<String>,
}

/// Fetch one compound's properties (by name or numeric CID) from PubChem PUG REST.
/// `Ok(None)` means PubChem doesn't know it.
async fn fetch_pubchem_props(http: &reqwest::Client, query: &str) -> anyhow::Result<Option<PubChemProps>> {
    const BASE: &str = "https://pubchem.ncbi.nlm.nih.gov/rest/pug/compound";
    let ns = if query.chars().all(|c| c.is_ascii_digit()) { "cid" } else { "name" };
    let props = reqwest::Url::parse(&format!(
        "{BASE}/{ns}/{}/property/Title,IUPACName,MolecularFormula,MolecularWeight,SMILES,InChIKey/JSON",
        urlencode(query)
    ))?;
    let resp = get_pubchem(http, props.as_str()).await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let v: Value = resp.error_for_status()?.json().await?;
    let p = &v["PropertyTable"]["Properties"][0];
    let s = |k: &str| p[k].as_str().map(String::from);
    Ok(Some(PubChemProps {
        cid: p["CID"].as_i64().context("CID")?,
        title: s("Title"),
        iupac_name: s("IUPACName"),
        formula: s("MolecularFormula").context("formula")?,
        molecular_weight: p["MolecularWeight"].as_str().and_then(|w| w.parse::<f64>().ok()).or(p["MolecularWeight"].as_f64()),
        smiles: s("SMILES").context("smiles")?,
        inchikey: s("InChIKey"),
    }))
}

/// Fetch one compound (by name or numeric CID) from PubChem PUG REST and upsert it with its 3D SDF.
/// Returns Ok(false) if PubChem doesn't know it.
pub async fn import_molecule(
    pool: &AnyPool,
    http: &reqwest::Client,
    query: &str,
    family: Option<&str>,
    tags: Option<&str>,
) -> anyhow::Result<bool> {
    let Some(p) = fetch_pubchem_props(http, query).await? else {
        return Ok(false);
    };
    let cid = p.cid;

    // 3D conformer (not available for every compound, e.g. ions or very large molecules)
    tokio::time::sleep(Duration::from_millis(250)).await;
    let sdf = fetch_sdf(http, cid).await?;

    // keep the user's own wording when they searched by name, else PubChem's title
    let by_name = !query.chars().all(|c| c.is_ascii_digit());
    let name = if by_name { query.to_string() } else { p.title.clone().unwrap_or_else(|| cid.to_string()) };
    sqlx::query(
        "INSERT INTO molecules (cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, sdf_3d, family, tags, model_source, source)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'pubchem')
         ON CONFLICT (cid) DO UPDATE SET name=excluded.name, iupac_name=excluded.iupac_name, formula=excluded.formula,
            molecular_weight=excluded.molecular_weight, smiles=excluded.smiles, inchikey=excluded.inchikey,
            sdf_3d=COALESCE(excluded.sdf_3d, molecules.sdf_3d), model_source=COALESCE(excluded.model_source, molecules.model_source),
            family=COALESCE(excluded.family, molecules.family), tags=COALESCE(excluded.tags, molecules.tags),
            source='pubchem'",
    )
    .bind(cid)
    .bind(name.clone())
    .bind(&p.iupac_name)
    .bind(&p.formula)
    .bind(p.molecular_weight)
    .bind(&p.smiles)
    .bind(&p.inchikey)
    .bind(sdf.as_deref())
    .bind(family)
    .bind(tags)
    .bind(sdf.as_ref().map(|_| "pubchem"))
    .execute(pool)
    .await?;
    // the enriched row replaces any offline seed row for this molecule (labels/description carry over)
    crate::seed::absorb_molecule_seed(pool, cid, &[query, &name]).await?;
    Ok(true)
}

/// Regenerate the bundled PubChem snapshot (`data/molecules_snapshot.json`) for every entry in the
/// seed file: CID, title, IUPAC name, formula, molecular weight, SMILES, InChIKey — no 3D SDFs.
/// Unresolved entries are listed and left out (they stay name-only seed rows). Returns how many
/// entries were written.
pub async fn export_molecule_snapshot(seed_file: &str, out_path: &std::path::Path) -> anyhow::Result<usize> {
    let entries: Vec<SeedEntry> = std::fs::read_to_string(seed_file)
        .with_context(|| format!("reading {seed_file}"))?
        .lines()
        .filter_map(parse_seed_line)
        .collect();
    let http = client()?;
    let mut molecules = Vec::new();
    let mut failed = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let q = &e.query;
        match fetch_pubchem_props(&http, q).await {
            Ok(Some(p)) => {
                println!("[{}/{}] {q}: CID {}", i + 1, entries.len(), p.cid);
                molecules.push(crate::seed::SnapshotMolecule {
                    name: q.clone(),
                    cid: p.cid,
                    title: p.title,
                    iupac_name: p.iupac_name,
                    formula: p.formula,
                    molecular_weight: p.molecular_weight,
                    smiles: p.smiles,
                    inchikey: p.inchikey,
                });
            }
            Ok(None) => {
                eprintln!("[{}/{}] {q}: not found in PubChem", i + 1, entries.len());
                failed.push(q.clone());
            }
            Err(err) => {
                eprintln!("[{}/{}] {q}: FAILED: {err:#}", i + 1, entries.len());
                failed.push(q.clone());
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await; // PubChem asks for <= 5 requests/second
    }
    if !failed.is_empty() {
        eprintln!("{} unresolved (left out of the snapshot; re-run to retry): {}", failed.len(), failed.join(", "));
    }
    let snapshot = crate::seed::MoleculeSnapshot {
        source: "PubChem PUG REST (https://pubchem.ncbi.nlm.nih.gov/rest/pug/compound),                  properties Title,IUPACName,MolecularFormula,MolecularWeight,SMILES,InChIKey"
            .into(),
        retrieved: today_utc(),
        regenerate: "cargo run -- export-molecule-snapshot".into(),
        molecules,
    };
    let n = snapshot.molecules.len();
    let json = serde_json::to_string_pretty(&snapshot)?;
    std::fs::write(out_path, json + "\n").with_context(|| format!("writing {}", out_path.display()))?;
    Ok(n)
}

/// Today's date in UTC as YYYY-MM-DD, from the system clock (no chrono dependency for one date).
fn today_utc() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    // civil-from-days algorithm (Howard Hinnant), days since 1970-01-01
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// PubChem's 3D conformer for a CID. `Ok(None)` means PubChem has none (404); busy responses (429/503) are
/// retried with backoff and become an error if they persist, so a busy server is never mistaken for "no model".
async fn fetch_sdf(http: &reqwest::Client, cid: i64) -> anyhow::Result<Option<String>> {
    let url = format!("https://pubchem.ncbi.nlm.nih.gov/rest/pug/compound/cid/{cid}/SDF?record_type=3d");
    for attempt in 0..5u64 {
        let r = http.get(&url).send().await?;
        match r.status() {
            s if s.is_success() => return Ok(Some(r.text().await?)),
            reqwest::StatusCode::NOT_FOUND => return Ok(None),
            reqwest::StatusCode::TOO_MANY_REQUESTS | reqwest::StatusCode::SERVICE_UNAVAILABLE => {
                tokio::time::sleep(Duration::from_secs(2 << attempt)).await;
            }
            s => anyhow::bail!("PubChem returned {s} for CID {cid}"),
        }
    }
    anyhow::bail!("PubChem stayed busy for CID {cid}")
}

/// Retry the 3D conformer fetch for every molecule that has no model. Returns how many were found.
pub async fn fetch_missing_3d(pool: &AnyPool) -> anyhow::Result<usize> {
    let http = client()?;
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT cid, name FROM molecules WHERE cid > 0 AND (sdf_3d IS NULL OR sdf_3d = '') ORDER BY name").fetch_all(pool).await?;
    let mut found = 0;
    for (i, (cid, name)) in rows.iter().enumerate() {
        match fetch_sdf(&http, *cid).await {
            Ok(Some(sdf)) => {
                sqlx::query("UPDATE molecules SET sdf_3d = $1, model_source = 'pubchem' WHERE cid = $2")
                    .bind(sdf)
                    .bind(*cid)
                    .execute(pool)
                    .await?;
                found += 1;
                println!("[{}/{}] {name}: ok", i + 1, rows.len());
            }
            Ok(None) => println!("[{}/{}] {name}: PubChem has no 3D conformer", i + 1, rows.len()),
            Err(e) => eprintln!("[{}/{}] {name}: FAILED: {e:#}", i + 1, rows.len()),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Ok(found)
}


/// Outcome of `fetch molecules --3d`.
pub struct Fetch3dReport {
    pub fetched: usize,
    pub already_present: usize,
    /// (name, cid) PubChem has no conformer for and no bundled model exists.
    pub missing: Vec<(String, i64)>,
    pub failed: Vec<String>,
}

/// Fetch PubChem 3D conformers straight to files: for every molecule in the
/// bundled snapshot with no `data/molecules_3d/<cid>.sdf` yet, download the
/// conformer SDF and write it, recording provenance in `index.csv`.
/// Existing files are never overwritten (the RDKit models stay RDKit), and
/// the database is not touched — `seed --only models` loads the files.
pub async fn fetch_3d_files(
    snapshot_path: &std::path::Path,
    models_dir: &std::path::Path,
) -> anyhow::Result<Fetch3dReport> {
    let text = std::fs::read_to_string(snapshot_path)
        .with_context(|| format!("reading {}", snapshot_path.display()))?;
    let snap: crate::seed::MoleculeSnapshot = serde_json::from_str(&text)
        .with_context(|| format!("parsing {}", snapshot_path.display()))?;
    std::fs::create_dir_all(models_dir)?;
    let mut index = crate::models::read_index(models_dir)?;
    // Backfill index entries for pre-existing unlisted files (RDKit models).
    for entry in std::fs::read_dir(models_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("sdf") {
            if let Some(cid) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i64>().ok()) {
                index.entry(cid).or_insert(crate::models::ModelIndexEntry {
                    cid,
                    source: "rdkit".into(),
                    retrieved: String::new(),
                });
            }
        }
    }
    let http = client()?;
    let mut report = Fetch3dReport { fetched: 0, already_present: 0, missing: Vec::new(), failed: Vec::new() };
    let todo: Vec<_> = snap.molecules.iter().filter(|m| {
        if models_dir.join(format!("{}.sdf", m.cid)).exists() {
            report.already_present += 1;
            false
        } else {
            true
        }
    }).collect();
    for (i, m) in todo.iter().enumerate() {
        match fetch_sdf(&http, m.cid).await {
            Ok(Some(sdf)) => {
                std::fs::write(models_dir.join(format!("{}.sdf", m.cid)), sdf)?;
                index.insert(m.cid, crate::models::ModelIndexEntry {
                    cid: m.cid,
                    source: "pubchem".into(),
                    retrieved: today_utc(),
                });
                report.fetched += 1;
                println!("[{}/{}] {} (CID {}): ok", i + 1, todo.len(), m.name, m.cid);
            }
            Ok(None) => {
                println!("[{}/{}] {} (CID {}): PubChem has no 3D conformer", i + 1, todo.len(), m.name, m.cid);
                report.missing.push((m.name.clone(), m.cid));
            }
            Err(e) => {
                eprintln!("[{}/{}] {} (CID {}): FAILED: {e:#}", i + 1, todo.len(), m.name, m.cid);
                report.failed.push(m.name.clone());
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await; // PubChem asks for <= 5 requests/second
    }
    crate::models::write_index(models_dir, &index)?;
    Ok(report)
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// One seed-file line: `name | family | tag, tag`. Family and tags are optional.
#[derive(Debug, PartialEq)]
pub struct SeedEntry {
    pub query: String,
    pub family: Option<String>,
    pub tags: Option<String>,
}

pub fn parse_seed_line(line: &str) -> Option<SeedEntry> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split('|').map(str::trim);
    let query = parts.next()?.to_string();
    let family = parts.next().filter(|s| !s.is_empty()).map(str::to_lowercase);
    // normalise "Gas, Fuel" -> "gas,fuel"
    let tags = parts
        .next()
        .map(|s| s.split(',').map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(","))
        .filter(|s| !s.is_empty());
    Some(SeedEntry { query, family, tags })
}

/// Import molecules by name/CID, or `--seed` for every entry in `seed_file`. Per-item failures are reported, not fatal.
/// Ad-hoc imports carry no labels and never erase existing ones.
pub async fn import_molecules(pool: &AnyPool, args: &[String], seed_file: &str) -> anyhow::Result<usize> {
    let entries: Vec<SeedEntry> = if args.first().map(String::as_str) == Some("--seed") {
        std::fs::read_to_string(seed_file)
            .with_context(|| format!("reading {seed_file}"))?
            .lines()
            .filter_map(parse_seed_line)
            .collect()
    } else {
        args.iter().map(|q| SeedEntry { query: q.clone(), family: None, tags: None }).collect()
    };
    let http = client()?;
    let mut n = 0;
    let mut failed = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let q = &e.query;
        match import_molecule(pool, &http, q, e.family.as_deref(), e.tags.as_deref()).await {
            Ok(true) => { n += 1; println!("[{}/{}] {q}: ok", i + 1, entries.len()); }
            Ok(false) => eprintln!("[{}/{}] {q}: not found in PubChem", i + 1, entries.len()),
            Err(e) => {
                eprintln!("[{}/{}] {q}: FAILED: {e:#}", i + 1, entries.len());
                failed.push(q.clone());
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await; // PubChem asks for <= 5 requests/second
    }
    if !failed.is_empty() {
        eprintln!("{} failed (re-run to retry; imports are safe to repeat): {}", failed.len(), failed.join(", "));
    }
    Ok(n)
}

#[cfg(test)]
mod molecule_tests {
    use super::{SeedEntry, parse_seed_line, today_utc, urlencode};
    #[test]
    fn encodes_names() {
        assert_eq!(urlencode("acetic acid"), "acetic%20acid");
        assert_eq!(urlencode("2-propanol"), "2-propanol");
        assert_eq!(urlencode("a/b?c"), "a%2Fb%3Fc");
    }

    #[test]
    fn today_is_a_date() {
        let t = today_utc();
        assert_eq!(t.len(), 10);
        assert!(t.starts_with("20"), "{t}");
    }

    #[test]
    fn parses_seed_lines() {
        assert_eq!(parse_seed_line("# comment"), None);
        assert_eq!(parse_seed_line("  "), None);
        assert_eq!(
            parse_seed_line("acetic acid | Carboxylic Acid | Food, Acid"),
            Some(SeedEntry { query: "acetic acid".into(), family: Some("carboxylic acid".into()), tags: Some("food,acid".into()) })
        );
        assert_eq!(parse_seed_line("water"), Some(SeedEntry { query: "water".into(), family: None, tags: None }));
        assert_eq!(parse_seed_line("heptane | alkane |"), Some(SeedEntry { query: "heptane".into(), family: Some("alkane".into()), tags: None }));
    }
}

// ---------------------------------------------------------------- Materials Project: solid-state materials

/// One seed-file line: `formula | name | family | tags | mp-id`. Everything after the formula is optional.
#[derive(Debug, PartialEq)]
pub struct MaterialSeed {
    pub formula: String,
    pub name: Option<String>,
    pub family: Option<String>,
    pub tags: Option<String>,
    pub mp_id: Option<String>,
}

pub fn parse_material_line(line: &str) -> Option<MaterialSeed> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut p = line.split('|').map(str::trim).map(|s| (!s.is_empty()).then(|| s.to_string()));
    let formula = p.next()??;
    let name = p.next().flatten();
    let family = p.next().flatten().map(|f| f.to_lowercase());
    let tags = p
        .next()
        .flatten()
        .map(|s| s.split(',').map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(","))
        .filter(|s| !s.is_empty());
    let mp_id = p.next().flatten();
    Some(MaterialSeed { formula, name, family, tags, mp_id })
}

#[derive(Debug)]
pub struct MaterialRow {
    pub id: String,
    pub formula: String,
    pub crystal_system: Option<String>,
    pub space_group: Option<String>,
    pub space_group_number: Option<i64>,
    pub nsites: Option<i64>,
    pub density: Option<f64>,
    pub band_gap: Option<f64>,
    pub energy_above_hull: Option<f64>,
    pub magnetic_ordering: Option<String>,
    pub total_magnetization: Option<f64>,
    pub cif: String,
}

/// Convert one Materials Project `materials/summary` document into a row (structure becomes a P1 CIF).
pub fn parse_mp_material(d: &Value) -> anyhow::Result<MaterialRow> {
    let id = d["material_id"].as_str().context("material_id")?.to_string();
    let (cif, nsites) = match standardized_cif(&id, &d["structure"]) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("note: {id}: using raw cell ({e:#})");
            (mp_structure_to_cif_raw(&id, &d["structure"])?, d["nsites"].as_u64().unwrap_or(0) as usize)
        }
    };
    Ok(MaterialRow {
        cif,
        formula: d["formula_pretty"].as_str().context("formula_pretty")?.to_string(),
        crystal_system: d["symmetry"]["crystal_system"].as_str().map(String::from),
        space_group: d["symmetry"]["symbol"].as_str().map(String::from),
        space_group_number: d["symmetry"]["number"].as_i64(),
        nsites: Some(nsites as i64),
        density: d["density"].as_f64(),
        band_gap: d["band_gap"].as_f64(),
        energy_above_hull: d["energy_above_hull"].as_f64(),
        magnetic_ordering: d["ordering"].as_str().filter(|o| *o != "Unknown").map(String::from),
        total_magnetization: d["total_magnetization"].as_f64(),
        id,
    })
}

async fn import_material(pool: &AnyPool, http: &reqwest::Client, key: &str, m: &MaterialSeed) -> anyhow::Result<Option<String>> {
    let fields = "material_id,formula_pretty,structure,symmetry,nsites,density,band_gap,energy_above_hull,ordering,total_magnetization";
    let mut q: Vec<(&str, String)> = vec![("_fields", fields.into()), ("_limit", "1".into())];
    match &m.mp_id {
        Some(id) => q.push(("material_ids", id.clone())),
        None => {
            // the most thermodynamically stable polymorph with this formula
            q.push(("formula", m.formula.clone()));
            q.push(("_sort_fields", "energy_above_hull".into()));
        }
    }
    let v: Value = http
        .get("https://api.materialsproject.org/materials/summary/")
        .header("X-API-KEY", key)
        .query(&q)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let Some(doc) = v["data"].as_array().and_then(|a| a.first()) else { return Ok(None) };
    let r = parse_mp_material(doc)?;
    sqlx::query(
        "INSERT INTO materials (id, name, formula, family, tags, crystal_system, space_group, space_group_number,
            nsites, density, band_gap, energy_above_hull, magnetic_ordering, total_magnetization, source, cif)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,'Materials Project',$15)
         ON CONFLICT (id) DO UPDATE SET name=excluded.name, formula=excluded.formula,
            family=COALESCE(excluded.family, materials.family), tags=COALESCE(excluded.tags, materials.tags),
            crystal_system=excluded.crystal_system, space_group=excluded.space_group,
            space_group_number=excluded.space_group_number, nsites=excluded.nsites, density=excluded.density,
            band_gap=excluded.band_gap, energy_above_hull=excluded.energy_above_hull,
            magnetic_ordering=excluded.magnetic_ordering, total_magnetization=excluded.total_magnetization, source=excluded.source, cif=excluded.cif",
    )
    .bind(&r.id)
    .bind(m.name.clone().unwrap_or_else(|| r.formula.clone()))
    .bind(&r.formula)
    .bind(m.family.clone())
    .bind(m.tags.clone())
    .bind(r.crystal_system.clone())
    .bind(r.space_group.clone())
    .bind(r.space_group_number)
    .bind(r.nsites)
    .bind(r.density)
    .bind(r.band_gap)
    .bind(r.energy_above_hull)
    .bind(r.magnetic_ordering.clone())
    .bind(r.total_magnetization)
    .bind(&r.cif)
    .execute(pool)
    .await?;
    // the enriched row replaces any offline seed row for this material (labels/description carry over)
    let display_name = m.name.clone().unwrap_or_else(|| r.formula.clone());
    crate::seed::absorb_material_seed(pool, &r.id, &display_name).await?;
    Ok(Some(r.id))
}

/// `--seed` imports every line of `seed_file`; otherwise each arg is a formula (no labels). Needs `MP_API_KEY`.
pub async fn import_materials(pool: &AnyPool, args: &[String], seed_file: &str) -> anyhow::Result<usize> {
    let key = std::env::var("MP_API_KEY").ok().filter(|k| !k.is_empty()).context("MP_API_KEY not set in .env")?;
    let seeds: Vec<MaterialSeed> = if args.first().map(String::as_str) == Some("--seed") {
        std::fs::read_to_string(seed_file)
            .with_context(|| format!("reading {seed_file}"))?
            .lines()
            .filter_map(parse_material_line)
            .collect()
    } else {
        args.iter().map(|f| MaterialSeed { formula: f.clone(), name: None, family: None, tags: None, mp_id: None }).collect()
    };
    let http = client()?;
    let mut n = 0;
    for (i, m) in seeds.iter().enumerate() {
        let label = m.name.as_deref().unwrap_or(&m.formula);
        match import_material(pool, &http, &key, m).await {
            Ok(Some(id)) => { n += 1; println!("[{}/{}] {label}: {id}", i + 1, seeds.len()); }
            Ok(None) => eprintln!("[{}/{}] {label}: no match in Materials Project", i + 1, seeds.len()),
            Err(e) => eprintln!("[{}/{}] {label}: FAILED: {e:#}", i + 1, seeds.len()),
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Ok(n)
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn parses_material_lines() {
        assert_eq!(parse_material_line("# c"), None);
        assert_eq!(
            parse_material_line("YBa2Cu3O7 | YBCO | Cuprate | Superconductor, High-Tc | mp-20674"),
            Some(MaterialSeed {
                formula: "YBa2Cu3O7".into(), name: Some("YBCO".into()), family: Some("cuprate".into()),
                tags: Some("superconductor,high-tc".into()), mp_id: Some("mp-20674".into()),
            })
        );
        assert_eq!(
            parse_material_line("GaAs"),
            Some(MaterialSeed { formula: "GaAs".into(), name: None, family: None, tags: None, mp_id: None })
        );
        assert_eq!(parse_material_line("GaN | | nitride").unwrap().name, None);
    }

    #[test]
    fn parses_mp_document() {
        let d = serde_json::json!({
            "material_id": "mp-2534", "formula_pretty": "GaAs", "nsites": 2, "density": 5.3, "band_gap": 0.2,
            "energy_above_hull": 0.0,
            "symmetry": {"symbol": "F-43m", "number": 216, "crystal_system": "Cubic"},
            "structure": {"lattice": {"a": 4.0, "b": 4.0, "c": 4.0, "alpha": 60.0, "beta": 60.0, "gamma": 60.0},
                "sites": [{"species": [{"element": "Ga", "occu": 1}], "abc": [0.0, 0.0, 0.0]},
                          {"species": [{"element": "As", "occu": 1}], "abc": [0.25, 0.25, 0.25]}]}
        });
        let r = parse_mp_material(&d).unwrap();
        assert_eq!((r.id.as_str(), r.formula.as_str(), r.space_group.as_deref()), ("mp-2534", "GaAs", Some("F-43m")));
        assert_eq!(r.space_group_number, Some(216));
        // the 2-atom primitive fcc cell (a_prim = 4.0, 60 deg) becomes the 8-atom cubic cell, a = 4*sqrt(2)
        assert_eq!(r.nsites, Some(8));
        assert!(r.cif.contains("_cell_length_a 5.65685"), "{}", r.cif);
        assert!(r.cif.contains("_cell_angle_alpha 90.0000"), "{}", r.cif);
        assert_eq!(r.cif.lines().filter(|l| l.starts_with("Ga")).count(), 4);
        assert_eq!(r.cif.lines().filter(|l| l.starts_with("As")).count(), 4);
    }
}
