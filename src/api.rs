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

pub fn router(
    pool: AnyPool,
    backend_state: crate::backend::BackendState,
    auth_state: crate::auth::AuthState,
) -> Router {
    // Maintenance flag shared with the backend wizard: writes
    // 503 while a backend migration copies (reads/status stay up).
    let maintenance = backend_state.maintenance.clone();
    let janus_mode = auth_state.is_janus();
    let app = Router::new()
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
        // prefix as every other Settings endpoint, so the auth
        // middleware's /api/settings/ = admin classification
        // covers the wizard with no route changes. Standalone:
        // the single local user can run it.
        .merge(crate::backend::backend_routes().with_state(backend_state))
        .merge(crate::auth::auth_routes().with_state(auth_state.clone()))
        .layer(axum::middleware::from_fn_with_state(
            auth_state,
            crate::auth::auth_middleware,
        ))
        // Outermost: during a backend migration, writes get a
        // clear 503 before auth/session work touches the source.
        .layer(axum::middleware::from_fn_with_state(
            maintenance,
            crate::backend::maintenance_guard,
        ));
    if janus_mode {
        // Same-origin only: the SPA is served by nginx on this
        // origin; permissive CORS would let any site ride the
        // session cookie's ambient authority (CSRF header is the
        // second wall).
        app
    } else {
        app.layer(CorsLayer::permissive()) // dev: SvelteKit on :5173
    }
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

    // ----- Janus auth: HTTP authorization matrix -----

    async fn auth_test_app(mode: crate::auth::AuthMode) -> (Router, AnyPool) {
        let pool = crate::db::test_pool().await;
        let config = crate::auth::AuthConfig {
            mode,
            issuer_url: "http://janus.test".into(),
            internal_url: "http://janus.test".into(),
            client_id: "periodic-lab".into(),
            client_secret: "test-secret".into(),
            public_url: "http://localhost:8080".into(),
            cookie_secure: false,
        };
        let backend_state = crate::backend::BackendState::new(
            pool.clone(),
            crate::db::DbConfig {
                database_url: "sqlite://:memory:".into(),
                db_schema: String::new(),
            },
        );
        let app = router(
            pool.clone(),
            backend_state,
            crate::auth::AuthState::new(pool.clone(), config),
        );
        (app, pool)
    }

    async fn add_session(pool: &AnyPool, sub: &str, roles: &[&str]) -> (String, String) {
        let t = 1_700_000_000i64;
        sqlx::query(
            "INSERT INTO app_users (sub, username, display_name, colour, roles_json, \
             first_seen_at, last_login_at) VALUES ($1, $2, $3, '#58a6ff', $4, $5, $6)",
        )
        .bind(sub)
        .bind(sub)
        .bind(sub)
        .bind(serde_json::json!(roles).to_string())
        .bind(t)
        .bind(t)
        .execute(pool)
        .await
        .unwrap();
        let token = format!("tok-{sub}");
        let csrf = format!("csrf-{sub}");
        sqlx::query(
            "INSERT INTO sessions (token_hash, sub, csrf_hash, created_at, expires_at, \
             last_seen_at) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(crate::auth::hash_token(&token))
        .bind(sub)
        .bind(crate::auth::hash_token(&csrf))
        .bind(t)
        .bind(4_102_444_800i64) // 2100-01-01
        .bind(t)
        .execute(pool)
        .await
        .unwrap();
        (token, csrf)
    }

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        session: Option<&(String, String)>,
        csrf: bool,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, String) {
        use tower::ServiceExt;
        let mut builder = axum::http::Request::builder().method(method).uri(uri);
        if let Some((token, csrf_token)) = session {
            builder = builder.header(
                axum::http::header::COOKIE,
                format!("periodic_lab_session={token}; periodic_lab_csrf={csrf_token}"),
            );
            if csrf {
                builder = builder.header("x-csrf-token", csrf_token);
            }
        }
        let req = match body {
            Some(b) => builder
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(b.to_string()))
                .unwrap(),
            None => builder.body(axum::body::Body::empty()).unwrap(),
        };
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&bytes).to_string())
    }

    #[tokio::test]
    async fn janus_authz_matrix() {
        let (app, pool) = auth_test_app(crate::auth::AuthMode::Janus).await;
        // Signed in through Janus but granted nothing yet (no
        // `login` role): the no-access state.
        let no_access = add_session(&pool, "noaccess-sub", &[]).await;
        let reader = add_session(&pool, "reader-sub", &["login", "read"]).await;
        let editor = add_session(&pool, "editor-sub", &["login", "read", "edit"]).await;
        let admin = add_session(&pool, "admin-sub", &["login", "read", "edit", "admin"]).await;

        // Public read stays public, anonymous included.
        for uri in [
            "/api/health",
            "/api/elements",
            "/api/glossary",
            "/api/molecules",
            "/api/molecules/facets",
            "/api/materials",
            "/api/materials/facets",
            "/api/me",
        ] {
            assert_eq!(call(&app, "GET", uri, None, false, None).await.0, StatusCode::OK, "anon GET {uri}");
        }
        // /api/me anonymous: janus mode, no user, no access.
        let (_, body) = call(&app, "GET", "/api/me", None, false, None).await;
        assert!(body.contains("\"mode\":\"janus\"") && body.contains("\"user\":null"), "{body}");
        assert!(body.contains("\"app_name\":\"Periodic Lab\"") && body.contains("\"has_access\":false"), "{body}");

        // No-access user: identity is reported (the chip shows
        // who they are) with has_access=false and empty roles,
        // public read still works, Settings is 403 with the
        // plain no-access sentence, not "insufficient role".
        let (_, body) = call(&app, "GET", "/api/me", Some(&no_access), false, None).await;
        assert!(body.contains("\"username\":\"noaccess-sub\""), "{body}");
        assert!(body.contains("\"has_access\":false") && body.contains("\"roles\":[]"), "{body}");
        assert_eq!(call(&app, "GET", "/api/elements", Some(&no_access), false, None).await.0, StatusCode::OK);
        assert_eq!(call(&app, "GET", "/api/glossary", Some(&no_access), false, None).await.0, StatusCode::OK);
        let (status, body) = call(&app, "GET", "/api/settings/collections", Some(&no_access), false, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(
            body.contains("You have not been granted access to this application yet"),
            "{body}"
        );
        // A granted reader reports has_access=true.
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"has_access\":true") && body.contains("\"login\""), "{body}");

        // Anonymous: every Settings route is 401 — collections,
        // reload/reset/export, glossary CRUD, backend wizard.
        for (m, uri, body) in [
            ("GET", "/api/settings/collections", None),
            ("POST", "/api/settings/reload/preview", Some(serde_json::json!({}))),
            ("POST", "/api/settings/reload", Some(serde_json::json!({}))),
            ("POST", "/api/settings/reset", Some(serde_json::json!({"confirm": true}))),
            ("POST", "/api/settings/export", Some(serde_json::json!({"mode": "overlay"}))),
            ("POST", "/api/settings/glossary", Some(serde_json::json!({"term": "X", "category": "c", "definition": "d"}))),
            ("PUT", "/api/settings/glossary/x", Some(serde_json::json!({"term": "X", "category": "c", "definition": "d"}))),
            ("DELETE", "/api/settings/glossary/x", None),
            ("GET", "/api/settings/backend", None),
            ("POST", "/api/settings/backend/test", Some(serde_json::json!({"target": {"kind": "sqlite", "sqlite_path": "/tmp/x.db"}}))),
            ("POST", "/api/settings/backend/migrate", Some(serde_json::json!({"target": {"kind": "sqlite", "sqlite_path": "/tmp/x.db"}}))),
        ] {
            assert_eq!(call(&app, m, uri, None, false, body).await.0, StatusCode::UNAUTHORIZED, "anon {m} {uri}");
        }

        // Read and edit both get 403 on Settings (`edit` grants
        // nothing here, glossary included), 200 on public read.
        for who in [&reader, &editor] {
            assert_eq!(call(&app, "GET", "/api/elements", Some(who), false, None).await.0, StatusCode::OK);
            assert_eq!(call(&app, "GET", "/api/settings/collections", Some(who), false, None).await.0, StatusCode::FORBIDDEN);
            assert_eq!(
                call(&app, "POST", "/api/settings/glossary", Some(who), true,
                     Some(serde_json::json!({"term": "X", "category": "c", "definition": "d"}))).await.0,
                StatusCode::FORBIDDEN
            );
            assert_eq!(call(&app, "GET", "/api/settings/backend", Some(who), false, None).await.0, StatusCode::FORBIDDEN);
            assert_eq!(
                call(&app, "POST", "/api/settings/reset", Some(who), true,
                     Some(serde_json::json!({"confirm": true}))).await.0,
                StatusCode::FORBIDDEN
            );
        }

        // Logout deletes the session row, so CSRF applies there
        // too (frontend sends the header). Without it: 403 and
        // the session survives; with it: 200. Reader's session
        // is spent by the successful logout, so this runs after
        // the reader checks above.
        assert_eq!(
            call(&app, "POST", "/auth/logout", Some(&reader), false, None).await.0,
            StatusCode::FORBIDDEN,
            "logout without CSRF header"
        );
        assert_eq!(call(&app, "GET", "/api/me", Some(&reader), false, None).await.0, StatusCode::OK);
        let (status, body) = call(&app, "POST", "/auth/logout", Some(&reader), true, None).await;
        assert_eq!(status, StatusCode::OK, "logout with CSRF header: {body}");
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"user\":null"), "session gone after logout: {body}");

        // Admin reaches Settings; CSRF still applies to mutations.
        assert_eq!(call(&app, "GET", "/api/settings/collections", Some(&admin), false, None).await.0, StatusCode::OK);
        assert_eq!(call(&app, "GET", "/api/settings/backend", Some(&admin), false, None).await.0, StatusCode::OK);
        assert_eq!(
            call(&app, "POST", "/api/settings/glossary", Some(&admin), false,
                 Some(serde_json::json!({"term": "Band gap", "category": "materials", "definition": "d"}))).await.0,
            StatusCode::FORBIDDEN,
            "admin mutation without CSRF header"
        );
        assert_eq!(
            call(&app, "POST", "/api/settings/glossary", Some(&admin), true,
                 Some(serde_json::json!({"term": "Band gap", "category": "materials", "definition": "d"}))).await.0,
            StatusCode::OK,
            "admin mutation with CSRF header"
        );
        // A stray bearer header must not disarm CSRF (no bearer
        // API surface in Periodic Lab).
        {
            use tower::ServiceExt;
            let req = axum::http::Request::builder()
                .method("POST")
                .uri("/api/settings/glossary")
                .header(
                    axum::http::header::COOKIE,
                    format!("periodic_lab_session={}; periodic_lab_csrf={}", admin.0, admin.1),
                )
                .header(axum::http::header::AUTHORIZATION, "Bearer junk")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({"term": "Y", "category": "c", "definition": "d"}).to_string(),
                ))
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        }
    }

    #[tokio::test]
    async fn janus_theme_preference() {
        // Per-user theme (migration 021): PUT /api/me/theme is
        // Authenticated-tier — any signed-in Janus user, not
        // admin/Settings — and /api/me reports the stored choice
        // so it follows the user across devices.
        let (app, pool) = auth_test_app(crate::auth::AuthMode::Janus).await;
        let no_access = add_session(&pool, "theme-noaccess-sub", &[]).await;
        let reader = add_session(&pool, "theme-reader-sub", &["login", "read"]).await;
        let other = add_session(&pool, "theme-other-sub", &["login", "read"]).await;

        // Anonymous: cannot store, and /api/me theme is null.
        assert_eq!(
            call(&app, "PUT", "/api/me/theme", None, false,
                 Some(serde_json::json!({"theme": "light"}))).await.0,
            StatusCode::UNAUTHORIZED
        );
        let (_, body) = call(&app, "GET", "/api/me", None, false, None).await;
        assert!(body.contains("\"theme\":null"), "{body}");
        // No stored preference yet: null, not a guessed default
        // (the frontend keeps its localStorage choice then).
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"theme\":null"), "{body}");

        // CSRF applies (cookie-authenticated mutation): without
        // the header 403 and nothing stored; with it, 200.
        assert_eq!(
            call(&app, "PUT", "/api/me/theme", Some(&reader), false,
                 Some(serde_json::json!({"theme": "light"}))).await.0,
            StatusCode::FORBIDDEN
        );
        let (status, body) = call(
            &app, "PUT", "/api/me/theme", Some(&reader), true,
            Some(serde_json::json!({"theme": "light"})),
        ).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("\"theme\":\"light\""), "{body}");
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"theme\":\"light\""), "{body}");
        // Another user's preference is untouched (still null).
        let (_, body) = call(&app, "GET", "/api/me", Some(&other), false, None).await;
        assert!(body.contains("\"theme\":null"), "{body}");

        // Toggling again upserts the same row, never a second.
        assert_eq!(
            call(&app, "PUT", "/api/me/theme", Some(&reader), true,
                 Some(serde_json::json!({"theme": "dark"}))).await.0,
            StatusCode::OK
        );
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"theme\":\"dark\""), "{body}");
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM user_preferences WHERE user_sub = 'theme-reader-sub'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n, 1);

        // Only dark/light: anything else is 400 and stores nothing.
        for bad in [
            serde_json::json!({"theme": "blue"}),
            serde_json::json!({"theme": "LIGHT"}),
            serde_json::json!({}),
            serde_json::json!({"theme": 42}),
        ] {
            assert_eq!(
                call(&app, "PUT", "/api/me/theme", Some(&reader), true, Some(bad.clone())).await.0,
                StatusCode::BAD_REQUEST,
                "{bad}"
            );
        }
        let (_, body) = call(&app, "GET", "/api/me", Some(&reader), false, None).await;
        assert!(body.contains("\"theme\":\"dark\""), "{body}");

        // Signed in but not granted Periodic Lab yet: still
        // their own preference, so still allowed (Settings
        // remains 403 for them, covered above).
        assert_eq!(
            call(&app, "PUT", "/api/me/theme", Some(&no_access), true,
                 Some(serde_json::json!({"theme": "light"}))).await.0,
            StatusCode::OK
        );
        let (_, body) = call(&app, "GET", "/api/me", Some(&no_access), false, None).await;
        assert!(body.contains("\"theme\":\"light\""), "{body}");
        assert!(body.contains("\"has_access\":false"), "{body}");
    }

    #[tokio::test]
    async fn standalone_settings_open_no_login() {
        // Standalone default: exactly today's behaviour — Settings
        // open, /api/me reports the local user, no CSRF needed.
        let (app, _pool) = auth_test_app(crate::auth::AuthMode::Standalone).await;
        assert_eq!(call(&app, "GET", "/api/settings/collections", None, false, None).await.0, StatusCode::OK);
        assert_eq!(call(&app, "GET", "/api/settings/backend", None, false, None).await.0, StatusCode::OK);
        assert_eq!(
            call(&app, "POST", "/api/settings/glossary", None, false,
                 Some(serde_json::json!({"term": "Band gap", "category": "materials", "definition": "d"}))).await.0,
            StatusCode::OK
        );
        let (_, body) = call(&app, "GET", "/api/me", None, false, None).await;
        assert!(body.contains("\"mode\":\"standalone\"") && body.contains("\"admin\""), "{body}");
        assert!(body.contains("\"has_access\":true"), "{body}");
        // Theme in standalone is the browser's localStorage, not
        // the server: /api/me reports null and the PUT endpoint
        // does not exist (the frontend never calls it there).
        assert!(body.contains("\"theme\":null"), "{body}");
        assert_eq!(
            call(&app, "PUT", "/api/me/theme", None, false,
                 Some(serde_json::json!({"theme": "light"}))).await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn nginx_proxies_every_backend_route_prefix() {
        // Route prefixes are part of the route table: if a new
        // backend prefix appears without an nginx location, the
        // SPA fallback silently swallows it (the Janus /oauth
        // 405 lesson, applied a third time).
        let nginx = include_str!("../docker/nginx.conf");
        let mut prefixes = std::collections::BTreeSet::new();
        for src in [
            include_str!("api.rs"),
            include_str!("auth.rs"),
            include_str!("backend.rs"),
        ] {
            for cap in src.match_indices(".route(\"") {
                let rest = &src[cap.0 + 8..];
                if let Some(end) = rest.find('"') {
                    let path = &rest[..end];
                    if let Some(first) = path.trim_start_matches('/').split('/').next() {
                        if !first.is_empty() {
                            prefixes.insert(first.to_string());
                        }
                    }
                }
            }
        }
        assert!(prefixes.contains("api") && prefixes.contains("auth"), "{prefixes:?}");
        for prefix in &prefixes {
            assert!(
                nginx.contains(&format!("/{prefix}/"))
                    || nginx.contains(&format!("({prefix}|"))
                    || nginx.contains(&format!("|{prefix})"))
                    || nginx.contains(&format!("|{prefix}|")),
                "nginx.conf does not proxy /{prefix}/ (route prefix from code)"
            );
        }
    }

    #[test]
    fn nginx_proxies_backchannel_logout() {
        // The generic prefix test above would pass on `auth`
        // alone even if this route vanished; pin the route and
        // its proxying together. Janus POSTs here
        // server-to-server — if nginx's SPA fallback swallowed
        // it, central logout would silently never arrive (the
        // /oauth 405 lesson in a new costume).
        let auth_src = include_str!("auth.rs");
        assert!(
            auth_src.contains(".route(\"/auth/backchannel-logout\", post(backchannel_logout))"),
            "backchannel-logout route missing from auth.rs"
        );
        let nginx = include_str!("../docker/nginx.conf");
        assert!(
            nginx.contains("location ~ ^/(api|auth)/"),
            "nginx.conf must proxy /auth/* (including /auth/backchannel-logout) to the api"
        );
        assert!(nginx.contains("proxy_pass http://api:3000;"));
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
