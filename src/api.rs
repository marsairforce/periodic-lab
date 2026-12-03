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
    pub source: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Material {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub summary: MaterialSummary,
    pub cif: String,
}

#[derive(Deserialize)]
struct MoleculeParams {
    q: Option<String>,
    family: Option<String>,
    tag: Option<String>,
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

/// `?q=` matches name, formula or SMILES; `?family=` and `?tag=` filter by taxonomy. All case-insensitive.
async fn molecules(State(pool): State<AnyPool>, Query(p): Query<MoleculeParams>) -> Result<Json<Vec<MoleculeSummary>>, ApiErr> {
    let pat = p.q.filter(|q| !q.is_empty()).map(|q| format!("%{}%", q.to_lowercase()));
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    // tags are stored as "a,b,c"; match a whole tag by wrapping both sides in commas
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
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
    .map(Json)
    .map_err(internal)
}

#[derive(Serialize)]
pub struct Facets {
    pub families: Vec<(String, usize)>,
    pub tags: Vec<(String, usize)>,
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
    Ok(Facets { families: sorted(fam), tags: sorted(tag) })
}

async fn facets(State(pool): State<AnyPool>) -> Result<Json<Facets>, ApiErr> {
    facet_counts(&pool, "molecules").await.map(Json)
}

async fn material_facets(State(pool): State<AnyPool>) -> Result<Json<Facets>, ApiErr> {
    facet_counts(&pool, "materials").await.map(Json)
}

const MATERIAL_COLS: &str = "id, name, formula, family, tags, crystal_system, space_group, space_group_number, nsites, density, band_gap, energy_above_hull, source";

/// `?q=` matches name, formula or id; `?family=` / `?tag=` filter by taxonomy (same semantics as molecules).
async fn materials(State(pool): State<AnyPool>, Query(p): Query<MoleculeParams>) -> Result<Json<Vec<MaterialSummary>>, ApiErr> {
    let pat = p.q.filter(|q| !q.is_empty()).map(|q| format!("%{}%", q.to_lowercase()));
    let family = p.family.filter(|f| !f.is_empty()).map(|f| f.to_lowercase());
    let tag = p.tag.filter(|t| !t.is_empty()).map(|t| format!("%,{},%", t.to_lowercase()));
    sqlx::query_as::<_, MaterialSummary>(&format!(
        "SELECT {MATERIAL_COLS} FROM materials
         WHERE ($1 IS NULL OR LOWER(name) LIKE $1 OR LOWER(formula) LIKE $1 OR LOWER(id) LIKE $1)
           AND ($2 IS NULL OR LOWER(family) = $2)
           AND ($3 IS NULL OR (',' || COALESCE(tags, '') || ',') LIKE $3)
         ORDER BY name"
    ))
    .bind(pat)
    .bind(family)
    .bind(tag)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(internal)
}

/// `id` is a source id (mp-1234), a formula, or a name (case-insensitive).
async fn material(State(pool): State<AnyPool>, Path(id): Path<String>) -> Result<Json<Material>, ApiErr> {
    sqlx::query_as::<_, Material>(&format!(
        "SELECT {MATERIAL_COLS}, cif FROM materials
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
        "SELECT cid, name, iupac_name, formula, molecular_weight, smiles, inchikey, family, tags, sdf_3d FROM molecules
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
