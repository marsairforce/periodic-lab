use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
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

pub fn router(pool: AnyPool) -> Router {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/elements", get(list))
        .route("/api/elements/{id}", get(one))
        .route("/api/elements/{id}/crystals", get(crystals))
        .route("/api/elements/{id}/spectrum", get(spectrum))
        .route("/api/elements/{id}/isotopes", get(isotopes))
        .route("/api/molecules", get(molecules))
        .route("/api/molecules/facets", get(facets))
        .route("/api/molecules/{id}", get(molecule))
        .route("/api/materials", get(materials))
        .route("/api/materials/facets", get(material_facets))
        .route("/api/materials/{id}", get(material))
        .layer(CorsLayer::permissive()) // dev: SvelteKit on :5173
        .with_state(pool)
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
    let pat = p.q.filter(|q| !q.is_empty()).map(|q| format!("%{}%", q.to_lowercase()));
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    // tags are stored as "a,b,c"; match a whole tag by wrapping both sides in commas
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
    let element = p.element.filter(|e| !e.is_empty());
    sqlx::query_as::<_, MoleculeSummary>(
        "SELECT cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, family, tags FROM molecules
         WHERE ($1 IS NULL OR LOWER(name) LIKE $1 OR LOWER(formula) LIKE $1 OR LOWER(smiles) LIKE $1)
           AND ($2 IS NULL OR LOWER(family) = $2)
           AND ($3 IS NULL OR (',' || COALESCE(tags, '') || ',') LIKE $3)
         ORDER BY name",
    )
    .bind(pat)
    .bind(family)
    .bind(tag)
    .fetch_all(&pool)
    .await
    .map(|rows| Json(rows.into_iter().filter(|m| has_element(&m.formula, &element)).collect()))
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

const MATERIAL_COLS: &str = "id, name, formula, family, tags, crystal_system, space_group, space_group_number, nsites, density, band_gap, energy_above_hull, magnetic_ordering, total_magnetization, source";

/// `?q=` matches name, formula or id; `?family=` / `?tag=` filter by taxonomy (same semantics as molecules).
async fn materials(State(pool): State<AnyPool>, Query(p): Query<MoleculeParams>) -> Result<Json<Vec<MaterialSummary>>, ApiErr> {
    let pat = p.q.filter(|q| !q.is_empty()).map(|q| format!("%{}%", q.to_lowercase()));
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
    let element = p.element.filter(|e| !e.is_empty());
    let ordering = p.ordering.filter(|o| !o.is_empty()).map(|o| o.to_uppercase());
    sqlx::query_as::<_, MaterialSummary>(&format!(
        "SELECT {MATERIAL_COLS} FROM materials
         WHERE ($1 IS NULL OR LOWER(name) LIKE $1 OR LOWER(formula) LIKE $1 OR LOWER(id) LIKE $1)
           AND ($2 IS NULL OR LOWER(family) = $2)
           AND ($3 IS NULL OR (',' || COALESCE(tags, '') || ',') LIKE $3)
           AND ($4 IS NULL OR UPPER(magnetic_ordering) = $4)
         ORDER BY name"
    ))
    .bind(pat)
    .bind(family)
    .bind(tag)
    .bind(ordering)
    .fetch_all(&pool)
    .await
    .map(|rows| Json(rows.into_iter().filter(|m| has_element(&m.formula, &element)).collect()))
    .map_err(internal)
}

/// `id` is a source id (mp-1234), a formula, or a name (case-insensitive).
async fn material(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Material>, ApiErr> {
    sqlx::query_as::<_, Material>(&format!(
        "SELECT {MATERIAL_COLS}, cif, uses FROM materials
         WHERE LOWER(id) = LOWER($1) OR LOWER(name) = LOWER($1) OR LOWER(formula) = LOWER($1)
         ORDER BY energy_above_hull LIMIT 1"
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
        "SELECT cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, family, tags, sdf_3d, model_source, uses FROM molecules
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
