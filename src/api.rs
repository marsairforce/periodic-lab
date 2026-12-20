use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use sqlx::{AnyPool, FromRow};
use tower_http::cors::CorsLayer;

#[derive(Debug, Serialize, FromRow)]
pub struct Element {
    pub atomic_number: i64,
    pub symbol: String,
    pub name: String,
    pub atomic_mass: Option<f64>,
    pub category: Option<String>,
    pub period: i64,
    pub group_num: Option<i64>,
    pub block: Option<String>,
    pub standard_state: Option<String>,
    pub electron_configuration: Option<String>,
    pub electronegativity: Option<f64>,
    pub atomic_radius: Option<f64>,
    pub ionization_energy: Option<f64>,
    pub electron_affinity: Option<f64>,
    pub oxidation_states: Option<String>,
    pub density: Option<f64>,
    pub melting_point: Option<f64>,
    pub boiling_point: Option<f64>,
    pub year_discovered: Option<String>,
    pub cpk_hex: Option<String>,
    pub summary: Option<String>,
    pub image_url: Option<String>,
    pub summary_source: Option<String>,
    pub summary_license: Option<String>,
    pub image_credit: Option<String>,
    pub image_page: Option<String>,
    pub crust_ppm: Option<f64>,
    pub ocean_mg_l: Option<f64>,
    pub solar_ppma: Option<f64>,
    pub human_ppm: Option<f64>,
}

/// Element symbols in a formula, e.g. "Sr2CaCu2(BiO4)2" -> ["Sr","Ca","Cu","Bi","O"]. An uppercase letter starts a
/// symbol and one following lowercase letter belongs to it, so "C" never matches "Ca" or "Cu".
pub fn elements_in(formula: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut chars = formula.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_uppercase() {
            let mut s = c.to_string();
            if let Some(n) = chars.peek().copied().filter(char::is_ascii_lowercase) {
                s.push(n);
                chars.next();
            }
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// Case-insensitive substring match against any of the fields.
fn contains_ci(fields: &[&str], q: &str) -> bool {
    let q = q.to_lowercase();
    fields.iter().any(|f| f.to_lowercase().contains(&q))
}

type Counts = std::collections::BTreeMap<String, u32>;

/// Expand parenthesised groups textually: "Ca(OH)2" -> "CaOHOH", "(CH3)2" -> "CH3CH3".
fn expand_groups(s: &str) -> String {
    let mut s = s.to_string();
    while let Some(open) = s.rfind('(') {
        let Some(close) = s[open..].find(')').map(|i| open + i) else { break };
        let digits: String = s[close + 1..].chars().take_while(char::is_ascii_digit).collect();
        let times = digits.parse::<usize>().unwrap_or(1).clamp(1, 99);
        let inner = s[open + 1..close].repeat(times);
        s = format!("{}{}{}", &s[..open], inner, &s[close + 1 + digits.len()..]);
    }
    s
}

/// Element counts of a stored formula: "ClH" -> {Cl:1, H:1}. A trailing charge ("AmO2-4") is ignored.
/// Returns None if it contains anything that is not an element symbol.
pub fn formula_counts(formula: &str) -> Option<Counts> {
    let body = expand_groups(formula);
    let body = body.split(['-', '+']).next().unwrap_or("");
    let chars: Vec<char> = body.chars().collect();
    let (mut i, mut out) = (0, Counts::new());
    while i < chars.len() {
        if !chars[i].is_ascii_uppercase() {
            return None;
        }
        let mut sym = chars[i].to_string();
        i += 1;
        if i < chars.len() && chars[i].is_ascii_lowercase() {
            sym.push(chars[i]);
            i += 1;
        }
        if !crate::sources::SYMBOLS.contains(&sym.as_str()) {
            return None;
        }
        let digits: String = chars[i..].iter().take_while(|c| c.is_ascii_digit()).collect();
        i += digits.len();
        *out.entry(sym).or_default() += digits.parse::<u32>().unwrap_or(1);
    }
    (!out.is_empty()).then_some(out)
}

/// Every way to read what the user typed as a formula, ignoring case: "hcl" is H+Cl (C+L is not an element), "co"
/// is either Co (cobalt) or C+O (carbon monoxide). Empty if it does not look like a formula.
pub fn query_counts(q: &str) -> Vec<Counts> {
    let q: Vec<char> = expand_groups(&q.replace(' ', "")).chars().collect();
    if q.is_empty() || !q.iter().all(|c| c.is_ascii_alphanumeric()) {
        return Vec::new();
    }
    fn go(q: &[char], i: usize, cur: Counts, out: &mut Vec<Counts>) {
        if out.len() >= 32 {
            return;
        }
        if i == q.len() {
            out.push(cur);
            return;
        }
        for len in [2, 1] {
            if i + len > q.len() {
                continue;
            }
            let word: String = q[i..i + len].iter().collect::<String>().to_lowercase();
            let Some(sym) = crate::sources::SYMBOLS.iter().find(|s| s.to_lowercase() == word) else { continue };
            let digits: String = q[i + len..].iter().take_while(|c| c.is_ascii_digit()).collect();
            let mut next = cur.clone();
            *next.entry(sym.to_string()).or_default() += digits.parse::<u32>().unwrap_or(1);
            go(q, i + len + digits.len(), next, out);
        }
    }
    let mut out = Vec::new();
    go(&q, 0, Counts::new(), &mut out);
    out
}

/// True if the query reads as a formula with the same atoms as `formula`, in any order ("HCl" finds "ClH").
fn formula_match(query: &str, formula: &str) -> bool {
    let Some(have) = formula_counts(formula) else { return false };
    query_counts(query).iter().any(|c| *c == have)
}

fn has_element(formula: &str, element: &Option<String>) -> bool {
    element.as_deref().is_none_or(|e| elements_in(formula).iter().any(|x| x == e))
}

#[derive(Debug, Serialize, FromRow)]
pub struct Crystal {
    pub symbol: String,
    pub label: String,
    pub cif: String,
    pub source: Option<String>,
    pub space_group: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct SpectralLine {
    pub wavelength_nm: f64,
    pub intensity: f64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct IsotopeRow {
    pub label: String,
    pub mass_number: i64,
    pub atomic_mass: f64,
    pub abundance: f64,
    pub stable: Option<i64>,
    pub half_life: Option<String>,
    pub decay: Option<String>,
}

/// Molecule without the (large) 3D SDF, for lists.
#[derive(Debug, Serialize, FromRow)]
pub struct MoleculeSummary {
    pub cid: i64,
    pub name: String,
    pub iupac_name: Option<String>,
    pub formula: String,
    pub molecular_weight: Option<f64>,
    pub smiles: String,
    pub inchikey: Option<String>,
    pub family: Option<String>,
    pub tags: Option<String>,
    /// 'seed' (name/labels only), 'snapshot' (bundled PubChem snapshot: formula/SMILES, no 3D
    /// fetched yet) or 'pubchem' (enriched by the importer).
    pub source: Option<String>,
    /// 1 for a name-only seed row (no structure yet), 0 once it has formula/SMILES.
    pub seed_only: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Molecule {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub summary: MoleculeSummary,
    pub sdf_3d: Option<String>,
    pub model_source: Option<String>,
    pub uses: Option<String>,
}

/// Material without the (large) CIF, for lists.
#[derive(Debug, Serialize, FromRow)]
pub struct MaterialSummary {
    pub id: String,
    pub name: String,
    pub formula: String,
    pub family: Option<String>,
    pub tags: Option<String>,
    pub crystal_system: Option<String>,
    pub space_group: Option<String>,
    pub space_group_number: Option<i64>,
    pub nsites: Option<i64>,
    pub density: Option<f64>,
    pub band_gap: Option<f64>,
    pub energy_above_hull: Option<f64>,
    pub magnetic_ordering: Option<String>,
    pub total_magnetization: Option<f64>,
    pub source: String,
    /// 1 for an offline seed row (name/formula/labels only, no CIF yet), 0 once enriched.
    pub seed_only: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Material {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub summary: MaterialSummary,
    pub cif: String,
    pub uses: Option<String>,
}

#[derive(Deserialize)]
struct MoleculeParams {
    q: Option<String>,
    family: Option<String>,
    tag: Option<String>,
    /// Element symbol, e.g. `Ga`: only compounds whose formula contains it.
    element: Option<String>,
    /// Materials only: magnetic ordering code (FM, AFM, FiM, NM).
    ordering: Option<String>,
}

#[derive(Deserialize)]
struct ListParams {
    category: Option<String>,
    block: Option<String>,
}

pub fn router(pool: AnyPool, backend_state: crate::backend::BackendState) -> Router {
    // Maintenance flag shared with the backend wizard: writes
    // 503 while a backend migration copies (reads/status stay up).
    let maintenance = backend_state.maintenance.clone();
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/elements", get(list))
        .route("/api/elements/{id}", get(one))
        .route("/api/glossary", get(glossary))
        .route("/api/elements/{id}/crystals", get(crystals))
        .route("/api/elements/{id}/spectrum", get(spectrum))
        .route("/api/elements/{id}/isotopes", get(isotopes))
        .route("/api/molecules", get(molecules))
        .route("/api/molecules/facets", get(facets))
        .route("/api/molecules/{id}", get(molecule))
        .route("/api/materials", get(materials))
        .route("/api/materials/facets", get(material_facets))
        .route("/api/materials/{id}", get(material))
        .route("/api/settings/collections", get(settings_collections))
        .route("/api/settings/reload/preview", post(settings_reload_preview))
        .route("/api/settings/reload", post(settings_reload))
        .route("/api/settings/reset", post(settings_reset))
        .route("/api/settings/export", post(settings_export))
        .route("/api/settings/glossary", post(settings_glossary_create))
        .route("/api/settings/glossary/{slug}", put(settings_glossary_update).delete(settings_glossary_delete))
        .with_state(pool)
        // Settings backend wizard (/api/settings/backend*): same
        // prefix as every other Settings endpoint, so when Janus
        // indoctrination classifies /api/settings/ as app-admin,
        // the wizard is covered with no route changes. Standalone
        // today: the single local user can run it.
        .merge(crate::backend::backend_routes().with_state(backend_state))
        .layer(axum::middleware::from_fn_with_state(
            maintenance,
            crate::backend::maintenance_guard,
        ))
        .layer(CorsLayer::permissive()) // dev: SvelteKit on :5173
}

type ApiErr = (StatusCode, String);
fn internal(e: sqlx::Error) -> ApiErr {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn list(State(pool): State<AnyPool>, Query(p): Query<ListParams>) -> Result<Json<Vec<Element>>, ApiErr> {
    let rows = sqlx::query_as::<_, Element>(
        "SELECT * FROM elements
         WHERE ($1 IS NULL OR category = $1) AND ($2 IS NULL OR block = $2)
         ORDER BY atomic_number",
    )
    .bind(p.category)
    .bind(p.block)
    .fetch_all(&pool)
    .await
    .map_err(internal)?;
    Ok(Json(rows))
}

/// `id` is an atomic number or a symbol (case-insensitive).
async fn one(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Element>, ApiErr> {
    let z: i64 = id.parse().unwrap_or(-1);
    sqlx::query_as::<_, Element>("SELECT * FROM elements WHERE atomic_number = $1 OR LOWER(symbol) = LOWER($2)")
        .bind(z)
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(internal)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "no such element".into()))
}

#[derive(Serialize, FromRow)]
struct GlossaryRow {
    slug: String,
    term: String,
    category: String,
    definition: String,
    see_also: String,
}

#[derive(Serialize)]
struct GlossaryEntry {
    slug: String,
    term: String,
    category: String,
    definition: String,
    see_also: Vec<String>,
}

async fn glossary(State(pool): State<AnyPool>) -> Result<Json<Vec<GlossaryEntry>>, ApiErr> {
    let rows = sqlx::query_as::<_, GlossaryRow>("SELECT slug, term, category, definition, see_also FROM glossary ORDER BY LOWER(term)")
        .fetch_all(&pool)
        .await
        .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(|r| GlossaryEntry {
                see_also: r.see_also.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
                slug: r.slug,
                term: r.term,
                category: r.category,
                definition: r.definition,
            })
            .collect(),
    ))
}

async fn crystals(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Vec<Crystal>>, ApiErr> {
    let z: i64 = id.parse().unwrap_or(-1);
    sqlx::query_as::<_, Crystal>(
        "SELECT c.symbol, c.label, c.cif, c.source, c.space_group FROM crystal_structures c
         JOIN elements e ON e.symbol = c.symbol
         WHERE e.atomic_number = $1 OR LOWER(e.symbol) = LOWER($2)
         ORDER BY c.label",
    )
    .bind(z)
    .bind(id)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(internal)
}

async fn spectrum(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Vec<SpectralLine>>, ApiErr> {
    let z: i64 = id.parse().unwrap_or(-1);
    sqlx::query_as::<_, SpectralLine>(
        "SELECT s.wavelength_nm, s.intensity FROM spectral_lines s
         JOIN elements e ON e.symbol = s.symbol
         WHERE e.atomic_number = $1 OR LOWER(e.symbol) = LOWER($2)
         ORDER BY s.wavelength_nm",
    )
    .bind(z)
    .bind(id)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(internal)
}

async fn isotopes(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Vec<IsotopeRow>>, ApiErr> {
    let z: i64 = id.parse().unwrap_or(-1);
    sqlx::query_as::<_, IsotopeRow>(
        "SELECT i.label, i.mass_number, i.atomic_mass, i.abundance, i.stable, i.half_life, i.decay FROM isotopes i
         JOIN elements e ON e.atomic_number = i.atomic_number
         WHERE e.atomic_number = $1 OR LOWER(e.symbol) = LOWER($2)
         ORDER BY i.mass_number",
    )
    .bind(z)
    .bind(id)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(internal)
}

/// `?q=` matches name, formula or SMILES; `?family=` and `?tag=` filter by taxonomy. All case-insensitive.
async fn molecules(State(pool): State<AnyPool>, Query(p): Query<MoleculeParams>) -> Result<Json<Vec<MoleculeSummary>>, ApiErr> {
    let q = p.q.filter(|q| !q.trim().is_empty()).map(|q| q.trim().to_string());
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    // tags are stored as "a,b,c"; match a whole tag by wrapping both sides in commas
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
    let element = p.element.filter(|e| !e.is_empty());
    sqlx::query_as::<_, MoleculeSummary>(
        "SELECT cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, family, tags, source, CAST(CASE WHEN cid < 0 THEN 1 ELSE 0 END AS BIGINT) AS seed_only FROM molecules
         WHERE ($1 IS NULL OR LOWER(family) = $1)
           AND ($2 IS NULL OR LOWER(',' || COALESCE(tags, '') || ',') LIKE $2)
         ORDER BY name",
    )
    .bind(family)
    .bind(tag)
    .fetch_all(&pool)
    .await
    .map(|rows| {
        let mut hits: Vec<MoleculeSummary> = rows
            .into_iter()
            .filter(|m| has_element(&m.formula, &element))
            // text in name/formula/SMILES, or the same atoms in any order ("HCl" finds "ClH")
            .filter(|m| q.as_deref().is_none_or(|q| contains_ci(&[&m.name, &m.formula, &m.smiles], q) || formula_match(q, &m.formula)))
            .collect();
        // an exact formula match ("HCl" = ClH) comes before incidental substring hits (CHCl3)
        if let Some(q) = &q {
            hits.sort_by_key(|m| !formula_match(q, &m.formula));
        }
        Json(hits)
    })
    .map_err(internal)
}

#[derive(Serialize)]
pub struct Facets {
    pub families: Vec<(String, usize)>,
    pub tags: Vec<(String, usize)>,
    /// Materials only: magnetic ordering codes with counts (empty for molecules).
    pub orderings: Vec<(String, usize)>,
}

/// Family and tag counts for the filter chips, most common first. `table` is always a compile-time constant.
async fn facet_counts(pool: &AnyPool, table: &'static str) -> Result<Facets, ApiErr> {
    use std::collections::BTreeMap;
    let rows: Vec<(Option<String>, Option<String>)> = sqlx::query_as(&format!("SELECT family, tags FROM {table}"))
        .fetch_all(pool)
        .await
        .map_err(internal)?;
    let (mut fam, mut tag) = (BTreeMap::<String, usize>::new(), BTreeMap::<String, usize>::new());
    for (f, t) in rows {
        if let Some(f) = f.filter(|f| !f.is_empty()) {
            *fam.entry(f).or_default() += 1;
        }
        for t in t.iter().flat_map(|t| t.split(',')).filter(|t| !t.is_empty()) {
            *tag.entry(t.to_string()).or_default() += 1;
        }
    }
    let sorted = |m: BTreeMap<String, usize>| {
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    };
    let orderings = if table == "materials" {
        let rows: Vec<(String, i64)> = sqlx::query_as("SELECT magnetic_ordering, COUNT(*) FROM materials WHERE magnetic_ordering IS NOT NULL GROUP BY magnetic_ordering ORDER BY COUNT(*) DESC")
            .fetch_all(pool)
            .await
            .map_err(internal)?;
        rows.into_iter().map(|(o, n)| (o, n as usize)).collect()
    } else {
        Vec::new()
    };
    Ok(Facets { families: sorted(fam), tags: sorted(tag), orderings })
}

async fn facets(State(pool): State<AnyPool>) -> Result<Json<Facets>, ApiErr> {
    facet_counts(&pool, "molecules").await.map(Json)
}

async fn material_facets(State(pool): State<AnyPool>) -> Result<Json<Facets>, ApiErr> {
    facet_counts(&pool, "materials").await.map(Json)
}

const MATERIAL_COLS: &str = "id, name, formula, family, tags, crystal_system, space_group, space_group_number, nsites, density, band_gap, energy_above_hull, magnetic_ordering, total_magnetization, source, CAST(CASE WHEN source = 'seed' THEN 1 ELSE 0 END AS BIGINT) AS seed_only";

/// `?q=` matches name, formula or id; `?family=` / `?tag=` filter by taxonomy (same semantics as molecules).
async fn materials(State(pool): State<AnyPool>, Query(p): Query<MoleculeParams>) -> Result<Json<Vec<MaterialSummary>>, ApiErr> {
    let q = p.q.filter(|q| !q.trim().is_empty()).map(|q| q.trim().to_string());
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
    let element = p.element.filter(|e| !e.is_empty());
    let ordering = p.ordering.filter(|o| !o.is_empty()).map(|o| o.to_uppercase());
    sqlx::query_as::<_, MaterialSummary>(&format!(
        "SELECT {MATERIAL_COLS} FROM materials
         WHERE ($1 IS NULL OR LOWER(family) = $1)
           AND ($2 IS NULL OR LOWER(',' || COALESCE(tags, '') || ',') LIKE $2)
           AND ($3 IS NULL OR UPPER(magnetic_ordering) = $3)
         ORDER BY name"
    ))
    .bind(family)
    .bind(tag)
    .bind(ordering)
    .fetch_all(&pool)
    .await
    .map(|rows| {
        let mut hits: Vec<MaterialSummary> = rows
            .into_iter()
            .filter(|m| has_element(&m.formula, &element))
            .filter(|m| q.as_deref().is_none_or(|q| contains_ci(&[&m.name, &m.formula, &m.id], q) || formula_match(q, &m.formula)))
            .collect();
        if let Some(q) = &q {
            hits.sort_by_key(|m| !formula_match(q, &m.formula));
        }
        Json(hits)
    })
    .map_err(internal)
}

/// `id` is a source id (mp-1234), a formula, or a name (case-insensitive).
async fn material(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Material>, ApiErr> {
    sqlx::query_as::<_, Material>(&format!(
        "SELECT {MATERIAL_COLS}, cif, uses FROM materials
         WHERE LOWER(id) = LOWER($1) OR LOWER(name) = LOWER($1) OR LOWER(formula) = LOWER($1)
         ORDER BY energy_above_hull NULLS LAST LIMIT 1"
    ))
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(internal)?
    .map(Json)
    .ok_or((StatusCode::NOT_FOUND, "no such material".into()))
}

/// `id` is a PubChem CID or a name (case-insensitive).
async fn molecule(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Molecule>, ApiErr> {
    let cid: i64 = id.parse().unwrap_or(-1);
    sqlx::query_as::<_, Molecule>(
        "SELECT cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, family, tags, source, CAST(CASE WHEN cid < 0 THEN 1 ELSE 0 END AS BIGINT) AS seed_only, sdf_3d, model_source, uses FROM molecules
         WHERE cid = $1 OR LOWER(name) = LOWER($2)",
    )
    .bind(cid)
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(internal)?
    .map(Json)
    .ok_or((StatusCode::NOT_FOUND, "no such molecule".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_match_in_any_order() {
        let hit = |q: &str, f: &str| formula_match(q, f);
        assert!(hit("HCl", "ClH") && hit("hcl", "ClH") && hit("HCL", "ClH"));
        assert!(hit("H2SO4", "H2O4S") && hit("h2so4", "H2O4S"));
        assert!(hit("Ca(OH)2", "CaH2O2"));
        assert!(hit("CO", "CO") && hit("co", "CO") && hit("co", "Co"));
        assert!(!hit("C", "CH4") && !hit("HCl", "Cl2H") && !hit("water", "H2O"));
        assert_eq!(formula_counts("AmO2-4"), formula_counts("AmO2"));
        assert!(hit("ethanol", "C2H6O") == false);
    }

    #[test]
    fn tokenizes_formulas() {
        assert_eq!(elements_in("C2H6O"), ["C", "H", "O"]);
        assert_eq!(elements_in("Sr2CaCu2(BiO4)2"), ["Sr", "Ca", "Cu", "Bi", "O"]);
        assert_eq!(elements_in("CaF2"), ["Ca", "F"]);
    }

    #[test]
    fn carbon_does_not_match_calcium_or_copper() {
        let c = Some("C".to_string());
        assert!(has_element("C2H6", &c));
        assert!(!has_element("CaF2", &c));
        assert!(!has_element("Cu2O", &c));
        assert!(!has_element("HCl", &c));
        assert!(has_element("anything", &None));
    }
}


// ---------- Settings: import/export lifecycle (docs/seed-cli-design.md) ----------
fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()))
}
fn err500(e: anyhow::Error) -> ApiErr { (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")) }

async fn settings_collections(State(pool): State<AnyPool>) -> Result<Json<Vec<crate::datacli::CollectionInfo>>, ApiErr> {
    crate::datacli::collections(&pool, &data_dir()).await.map(Json).map_err(err500)
}
#[derive(Deserialize, Default)]
struct ReloadReq { only: Option<Vec<String>> }
async fn settings_reload_preview(State(pool): State<AnyPool>, Json(req): Json<ReloadReq>)
    -> Result<Json<Vec<crate::datacli::UnitReport>>, ApiErr> {
    let mut opts = crate::datacli::SeedOptions::new(data_dir());
    opts.only = req.only.unwrap_or_default();
    opts.check = true;
    crate::datacli::seed_run(&pool, &opts).await.map(Json).map_err(err500)
}
async fn settings_reload(State(pool): State<AnyPool>, Json(req): Json<ReloadReq>)
    -> Result<Json<Vec<crate::datacli::UnitReport>>, ApiErr> {
    let mut opts = crate::datacli::SeedOptions::new(data_dir());
    opts.only = req.only.unwrap_or_default();
    crate::datacli::seed_run(&pool, &opts).await.map(Json).map_err(err500)
}
#[derive(Deserialize)]
struct ResetReq { confirm: bool }
async fn settings_reset(State(pool): State<AnyPool>, Json(req): Json<ResetReq>)
    -> Result<Json<Vec<crate::datacli::UnitReport>>, ApiErr> {
    if !req.confirm {
        return Err((StatusCode::BAD_REQUEST, "reset requires {\"confirm\": true}".into()));
    }
    crate::datacli::reset(&pool, &data_dir()).await.map(Json).map_err(err500)
}
#[derive(Deserialize)]
struct ExportReq { mode: String, only: Option<Vec<String>> }
async fn settings_export(State(pool): State<AnyPool>, Json(req): Json<ExportReq>)
    -> Result<Json<Vec<String>>, ApiErr> {
    let mode = match req.mode.as_str() {
        "overlay" => crate::datacli::ExportMode::Overlay,
        "seed" => crate::datacli::ExportMode::Seed,
        _ => return Err((StatusCode::BAD_REQUEST, "mode must be overlay|seed".into())),
    };
    crate::datacli::export(&pool, &data_dir(), &req.only.unwrap_or_default(), mode).await.map(Json).map_err(err500)
}
#[derive(Deserialize)]
struct GlossaryReq { term: String, category: String, definition: String, see_also: Option<String> }
async fn settings_glossary_create(State(pool): State<AnyPool>, Json(req): Json<GlossaryReq>)
    -> Result<Json<serde_json::Value>, ApiErr> {
    let slug = crate::glossary::slugify(&req.term);
    sqlx::query("INSERT INTO glossary (slug,term,category,definition,see_also) VALUES ($1,$2,$3,$4,$5)")
        .bind(&slug).bind(&req.term).bind(&req.category).bind(&req.definition)
        .bind(req.see_also.unwrap_or_default()).execute(&pool).await.map_err(internal)?;
    Ok(Json(serde_json::json!({"slug": slug})))
}
async fn settings_glossary_update(State(pool): State<AnyPool>, Path(slug): Path<String>, Json(req): Json<GlossaryReq>)
    -> Result<Json<serde_json::Value>, ApiErr> {
    let n = sqlx::query("UPDATE glossary SET term=$1,category=$2,definition=$3,see_also=$4 WHERE slug=$5")
        .bind(&req.term).bind(&req.category).bind(&req.definition)
        .bind(req.see_also.unwrap_or_default()).bind(&slug).execute(&pool).await.map_err(internal)?.rows_affected();
    if n == 0 { return Err((StatusCode::NOT_FOUND, "no such glossary term".into())); }
    Ok(Json(serde_json::json!({"slug": slug})))
}
async fn settings_glossary_delete(State(pool): State<AnyPool>, Path(slug): Path<String>)
    -> Result<Json<serde_json::Value>, ApiErr> {
    let n = sqlx::query("DELETE FROM glossary WHERE slug=$1").bind(&slug).execute(&pool).await.map_err(internal)?.rows_affected();
    if n == 0 { return Err((StatusCode::NOT_FOUND, "no such glossary term".into())); }
    Ok(Json(serde_json::json!({"deleted": slug})))
}
